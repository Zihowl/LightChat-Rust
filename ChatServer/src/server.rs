use crate::config::{Config, BROADCAST_DEBOUNCE_MS, MAX_OUTBOX};
use crate::db;
use crate::handlers;
use crate::models::User;
use chrono::Local;
use serde_json::json;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode};
use sqlx::MySqlPool;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::TcpStream;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, watch, Notify};

pub fn log_console(msg: impl AsRef<str>) {
    println!("{}", msg.as_ref());
}

pub struct AppState {
    pub pool: MySqlPool,
    next_id: AtomicU64,
    clients: Mutex<HashMap<u64, Arc<ClientSession>>>,
    clients_by_email: Mutex<HashMap<String, Arc<ClientSession>>>,
    broadcast_scheduled: Mutex<bool>,
    event_tx: mpsc::Sender<(String, String)>,
}

impl AppState {
    pub async fn new(config: &Config) -> Arc<Self> {
        let pool = build_pool(config).await;
        let (event_tx, mut event_rx) =
            mpsc::channel::<(String, String)>(crate::config::EVENT_QUEUE_CAPACITY);
        let pool_events = pool.clone();
        tokio::spawn(async move {
            while let Some((event_type, description)) = event_rx.recv().await {
                db::insert_event(&pool_events, &event_type, &description).await;
            }
        });
        Arc::new(Self {
            pool,
            next_id: AtomicU64::new(0),
            clients: Mutex::new(HashMap::new()),
            clients_by_email: Mutex::new(HashMap::new()),
            broadcast_scheduled: Mutex::new(false),
            event_tx,
        })
    }

    pub fn next_client_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn log_event(&self, event_type: &str, description: &str) {
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
        let line = format!("[{}] {} - {}", timestamp, event_type, description);
        println!("{}", line);
        match self.event_tx.try_send((event_type.to_string(), description.to_string())) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => println!(
                "[SERVER] Cola de eventos llena ({}); evento descartado.",
                crate::config::EVENT_QUEUE_CAPACITY
            ),
            Err(TrySendError::Closed(_)) => {}
        }
    }

    pub fn register_email(&self, email: &str, client: &Arc<ClientSession>) {
        self.clients_by_email
            .lock()
            .unwrap()
            .insert(email.to_string(), client.clone());
    }

    pub fn unregister_email(&self, email: &str, client: &Arc<ClientSession>) {
        let mut map = self.clients_by_email.lock().unwrap();
        if let Some(existing) = map.get(email) {
            if Arc::ptr_eq(existing, client) {
                map.remove(email);
            }
        }
    }

    pub fn find_by_email(&self, email: &str) -> Option<Arc<ClientSession>> {
        self.clients_by_email.lock().unwrap().get(email).cloned()
    }

    pub fn remove_client(&self, id: u64) {
        let removed = self.clients.lock().unwrap().remove(&id);
        if let Some(client) = removed {
            if let Some(email) = client.email() {
                self.unregister_email(&email, &client);
            }
            log_console(format!("[Cliente #{}] DISCONNECTED", id));
        }
    }

    /// Encola un JSON crudo a un usuario por id (si está conectado).
    pub async fn push_to_user(self: &Arc<Self>, id_user: i32, json: &str) {
        if let Some(user) = db::get_user_by_id(&self.pool, id_user).await {
            if let Some(client) = self.find_by_email(&user.email) {
                client.send_message(json.to_string());
            }
        }
    }

    /// Igual que JavaServer.broadcastUserStatus: debounce de 50 ms + una consulta.
    pub fn broadcast_user_status(self: &Arc<Self>) {
        {
            let mut scheduled = self.broadcast_scheduled.lock().unwrap();
            if *scheduled {
                return;
            }
            *scheduled = true;
        }
        let state = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(BROADCAST_DEBOUNCE_MS)).await;
            state.flush_user_status_broadcast().await;
        });
    }

    async fn flush_user_status_broadcast(self: &Arc<Self>) {
        *self.broadcast_scheduled.lock().unwrap() = false;
        let users = Arc::new(db::get_all_users(&self.pool).await);
        let clients: Vec<Arc<ClientSession>> = self.clients.lock().unwrap().values().cloned().collect();
        for client in clients {
            if client.email().is_some() {
                client.enqueue_user_list_update(users.clone());
            }
        }
    }
}

async fn build_pool(config: &Config) -> MySqlPool {
    let Some(db) = &config.db else {
        // Pool perezoso: el servidor arranca y los DAO fallarán al consultar.
        let opts = MySqlConnectOptions::new().host("127.0.0.1").ssl_mode(MySqlSslMode::Disabled);
        return MySqlPoolOptions::new()
            .max_connections(config.pool_size)
            .acquire_timeout(config.acquire_timeout())
            .connect_lazy_with(opts);
    };
    let opts = MySqlConnectOptions::new()
        .host(&db.host)
        .port(db.port)
        .username(&db.user)
        .password(&db.password)
        .database(&db.database)
        .ssl_mode(MySqlSslMode::Disabled);
    MySqlPoolOptions::new()
        .max_connections(config.pool_size)
        .acquire_timeout(config.acquire_timeout())
        .connect_lazy_with(opts)
}

pub enum OutboxWork {
    Message(String),
    UserList(Arc<Vec<User>>),
}

struct OutboxState {
    open: bool,
    queue: VecDeque<String>,
    pending_users: Option<Arc<Vec<User>>>,
}

pub struct Outbox {
    state: Mutex<OutboxState>,
    notify: Notify,
}

impl Outbox {
    fn new() -> Self {
        Self {
            state: Mutex::new(OutboxState {
                open: true,
                queue: VecDeque::new(),
                pending_users: None,
            }),
            notify: Notify::new(),
        }
    }

    /// Devuelve false si la cola se desbordó (cliente lento).
    fn enqueue(&self, msg: String) -> bool {
        let mut st = self.state.lock().unwrap();
        if !st.open {
            return true;
        }
        if st.queue.len() >= MAX_OUTBOX {
            st.open = false;
            st.queue.clear();
            st.pending_users = None;
            drop(st);
            self.notify.notify_one();
            return false;
        }
        st.queue.push_back(msg);
        drop(st);
        self.notify.notify_one();
        true
    }

    fn set_pending_users(&self, users: Arc<Vec<User>>) {
        let mut st = self.state.lock().unwrap();
        if !st.open {
            return;
        }
        st.pending_users = Some(users);
        drop(st);
        self.notify.notify_one();
    }

    fn close(&self) {
        let mut st = self.state.lock().unwrap();
        st.open = false;
        st.queue.clear();
        st.pending_users = None;
        drop(st);
        self.notify.notify_waiters();
        self.notify.notify_one();
    }

    async fn next(&self) -> Option<OutboxWork> {
        loop {
            let notified = self.notify.notified();
            {
                let mut st = self.state.lock().unwrap();
                if !st.open {
                    return None;
                }
                if let Some(msg) = st.queue.pop_front() {
                    return Some(OutboxWork::Message(msg));
                }
                if let Some(users) = st.pending_users.take() {
                    return Some(OutboxWork::UserList(users));
                }
            }
            notified.await;
        }
    }
}

pub struct ClientSession {
    pub id: u64,
    pub state: Arc<AppState>,
    email: RwLock<Option<String>>,
    outbox: Outbox,
    shutdown_tx: watch::Sender<bool>,
}

impl ClientSession {
    fn new(id: u64, state: Arc<AppState>) -> Self {
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            id,
            state,
            email: RwLock::new(None),
            outbox: Outbox::new(),
            shutdown_tx,
        }
    }

    pub fn email(&self) -> Option<String> {
        self.email.read().unwrap().clone()
    }

    pub fn set_email(&self, email: Option<String>) {
        *self.email.write().unwrap() = email;
    }

    pub fn send_message(&self, msg: String) {
        if !self.outbox.enqueue(msg) {
            log_console(format!(
                "[Cliente #{}] Cola de salida llena ({}); desconectando cliente lento.",
                self.id, MAX_OUTBOX
            ));
            self.abort();
        }
    }

    pub fn enqueue_user_list_update(&self, users: Arc<Vec<User>>) {
        if self.email().is_none() {
            return;
        }
        self.outbox.set_pending_users(users);
    }

    fn abort(&self) {
        self.outbox.close();
        let _ = self.shutdown_tx.send(true);
    }
}

fn build_user_list_json(users: &[User], self_email: &str) -> Option<String> {
    let filtered: Vec<&User> = users.iter().filter(|u| u.email != self_email).collect();
    let response = json!({
        "type": "UPDATE_USERS_LIST",
        "users": filtered,
    });
    match serde_json::to_string(&response) {
        Ok(s) => Some(s),
        Err(e) => {
            println!("[SERVER] Error serializando lista de usuarios: {}", e);
            None
        }
    }
}

async fn writer_loop(mut writer: OwnedWriteHalf, session: Arc<ClientSession>) {
    while let Some(work) = session.outbox.next().await {
        let msg = match work {
            OutboxWork::Message(msg) => Some(msg),
            OutboxWork::UserList(users) => match session.email() {
                Some(email) => build_user_list_json(&users, &email),
                None => None,
            },
        };
        let Some(msg) = msg else { continue };
        let ok = match writer.write_all(msg.as_bytes()).await {
            Ok(()) => match writer.write_all(b"\n").await {
                Ok(()) => writer.flush().await.is_ok(),
                Err(_) => false,
            },
            Err(_) => false,
        };
        if !ok {
            session.abort();
            break;
        }
    }
    let _ = writer.shutdown().await;
}

pub async fn handle_connection(stream: TcpStream, id: u64, state: Arc<AppState>) {
    let addr = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    log_console(format!("[Cliente #{}] CONNECTED from {}", id, addr));
    let _ = stream.set_nodelay(true);

    let (read_half, write_half) = stream.into_split();
    let session = Arc::new(ClientSession::new(id, state.clone()));
    state.clients.lock().unwrap().insert(id, session.clone());

    let writer_session = session.clone();
    let writer_task = tokio::spawn(async move {
        writer_loop(write_half, writer_session).await;
    });

    let mut shutdown_rx = session.shutdown_tx.subscribe();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        line.clear();
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            res = reader.read_line(&mut line) => {
                match res {
                    Ok(0) => break,
                    Ok(_) => {
                        let raw = line.trim_end_matches(|c| c == '\n' || c == '\r').to_string();
                        log_console(format!("[Cliente #{}] JSON Crudo: {}", id, raw));
                        handlers::handle_line(&session, &raw).await;
                    }
                    Err(_) => break,
                }
            }
        }
    }

    let was_logged_in = session.email().is_some();
    let logged_email = session.email();

    drop(reader);
    session.abort();
    let _ = writer_task.await;

    if let Some(email) = logged_email {
        state.unregister_email(&email, &session);
        session.set_email(None);
        db::change_is_connected(&state.pool, &email, false).await;
        match db::get_user_by_email(&state.pool, &email).await {
            Some(user) => handlers::cleanup_temp_conversations(&state, user.id_user).await,
            None => log_console("Error setting database offline state on unexpected drop."),
        }
    }
    state.remove_client(id);
    if was_logged_in {
        state.broadcast_user_status();
    }
}
