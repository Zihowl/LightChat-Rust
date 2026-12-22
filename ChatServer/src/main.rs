mod config;
mod db;
mod handlers;
mod models;
mod server;

use config::{Config, SERVER_PORT};
use server::{log_console, AppState};
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::load();

    println!("==============================================");
    println!(" LightChat ChatServer (Rust)");
    println!("==============================================");
    match &config.db {
        Some(db) => println!(
            " BD: mysql://{}:{}@{}:{}/{}",
            db.user, "***", db.host, db.port, db.database
        ),
        None => println!(" BD: sin configurar (revisa .env)"),
    }
    println!(
        " Pool: max={} timeout={} ms",
        config.pool_size, config.borrow_timeout_ms
    );

    let state = AppState::new(&config).await;

    // Fuerza una conexión al arrancar para fallar rápido si la BD no responde,
    // igual que hace el servidor Java al construir el pool.
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => log_console("[SERVER] Conexión a BD verificada."),
        Err(e) => log_console(format!(
            "[SERVER] Advertencia: no se pudo verificar la conexión a BD: {}",
            e
        )),
    }

    let listener = TcpListener::bind(("0.0.0.0", SERVER_PORT)).await?;
    log_console(format!("Servidor iniciado en puerto {}", SERVER_PORT));

    loop {
        match listener.accept().await {
            Ok((stream, _addr)) => {
                let id = state.next_client_id();
                let state = Arc::clone(&state);
                tokio::spawn(async move {
                    server::handle_connection(stream, id, state).await;
                });
            }
            Err(e) => {
                log_console(format!("Error aceptando cliente: {}", e));
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}
