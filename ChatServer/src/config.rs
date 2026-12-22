use std::collections::HashMap;
use std::fs;
use std::time::Duration;

pub const SERVER_PORT: u16 = 1235;
pub const EVENT_QUEUE_CAPACITY: usize = 1000;
pub const MAX_OUTBOX: usize = 512;
pub const BROADCAST_DEBOUNCE_MS: u64 = 50;

#[derive(Clone, Debug)]
pub struct DbConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub db: Option<DbConfig>,
    pub pool_size: u32,
    pub borrow_timeout_ms: u64,
}

impl Config {
    /// Lee `.env` (como el servidor Java) y completa con variables de entorno.
    pub fn load() -> Self {
        let mut props: HashMap<String, String> = HashMap::new();
        match fs::read_to_string(".env") {
            Ok(content) => {
                for line in content.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    if let Some((k, v)) = line.split_once('=') {
                        props.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
            }
            Err(_) => {
                println!("[INFO] No local .env file found. Falling back to system environment.");
            }
        }

        let get = |key: &str| -> Option<String> {
            props
                .get(key)
                .cloned()
                .or_else(|| std::env::var(key).ok())
        };

        let db_url = get("DB_URL");
        let user = get("DB_USER").unwrap_or_default();
        let password = get("DB_PASSWORD").unwrap_or_default();
        let db = db_url.as_deref().and_then(parse_jdbc_url).map(|mut d| {
            d.user = user;
            d.password = password;
            d
        });
        if db.is_none() {
            eprintln!("[ERROR] DB settings missing! Please copy .env.example to .env and fill it out.");
        }

        let pool_size = parse_number(
            "DB_POOL_SIZE",
            get("DB_POOL_SIZE"),
            8,
            1,
            64,
        ) as u32;
        let borrow_timeout_ms = parse_number(
            "DB_POOL_TIMEOUT_MS",
            get("DB_POOL_TIMEOUT_MS"),
            2000,
            100,
            60000,
        ) as u64;

        Config {
            db,
            pool_size,
            borrow_timeout_ms,
        }
    }

    pub fn acquire_timeout(&self) -> Duration {
        Duration::from_millis(self.borrow_timeout_ms)
    }
}

/// Acepta `jdbc:mysql://host:port/db?...` (formato del `.env` original)
/// y también `mysql://host:port/db`.
fn parse_jdbc_url(url: &str) -> Option<DbConfig> {
    let rest = url
        .strip_prefix("jdbc:mysql://")
        .or_else(|| url.strip_prefix("mysql://"))?;
    let rest = rest.split('?').next().unwrap_or(rest);
    let (host_port, database) = rest.split_once('/')?;
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (host_port.to_string(), 3306),
    };
    Some(DbConfig {
        host,
        port,
        database: database.to_string(),
        user: String::new(),
        password: String::new(),
    })
}

fn parse_number(name: &str, value: Option<String>, default: i64, min: i64, max: i64) -> i64 {
    let Some(value) = value else {
        return default;
    };
    if value.trim().is_empty() {
        return default;
    }
    match value.trim().parse::<i64>() {
        Ok(parsed) => parsed.clamp(min, max),
        Err(_) => {
            println!(
                "[INFO] Valor no válido para {} ('{}'), usando {}",
                name, value, default
            );
            default
        }
    }
}
