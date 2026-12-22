# LightChat-Rust

Port en **Rust** del backend de **LightChat** (el `ChatServer` original en Java), manteniendo **sin cambios** el frontend Swing (`ChatClient`), el esquema de base de datos y el protocolo JSON por líneas. El objetivo es reutilizar exactamente el mismo cliente y la misma lógica de negocio, cambiando solo el lenguaje del servidor, para medir el efecto real del lenguaje/runtime.

> El cliente Java de `ChatClient/` es idéntico al original y no requiere ninguna modificación: el servidor Rust habla el mismo protocolo (`LOGIN`, `SIGNUP`, `SEND_MESSAGE`, grupos, amistades, historial, eventos, etc.) y devuelve las mismas respuestas JSON con los mismos nombres de campo.

## Estructura

```
ChatClient/           Frontend Swing original (sin cambios)
ChatServer/           Backend en Rust
  src/config.rs       Lectura de .env / variables de entorno y URL JDBC
  src/models.rs       Structs con los nombres JSON que espera el cliente
  src/db.rs           DAO (mismo SQL y misma lógica que los DAO Java)
  src/handlers.rs     Despacho y handlers del protocolo
  src/server.rs       Accept loop, sesiones, outbox, broadcast, eventos
  src/main.rs         Arranque
  schema.sql          Esquema canónico (idéntico al original)
  chatserver.service  Unidad systemd de ejemplo
apply-schema.sh       Aplica ChatServer/schema.sql usando el cliente mysql
lib/                  Dependencias Java del cliente original
docs/                 Documentación del proyecto original + notas del port
requerimientos/       Requerimientos originales
```

## Requisitos

- Rust estable (probado con `rustc 1.100.1` / `cargo 1.100.1`).
- MySQL 8 (probado con 8.0.46).
- Opcional: JDK para compilar/ejecutar el `ChatClient` original y el cliente `mysql` para `apply-schema.sh`.

## Configuración

```bash
cd ChatServer
cp .env.example .env
# editar DB_URL, DB_USER y DB_PASSWORD
```

Variables:

| Variable | Obligatoria | Por defecto | Descripción |
|---|---|---|---|
| `DB_URL` | sí | — | `jdbc:mysql://host:port/base` (se acepta también `mysql://host:port/base`); se ignoran parámetros tras `?` |
| `DB_USER` | sí | — | Usuario MySQL |
| `DB_PASSWORD` | sí | — | Contraseña MySQL |
| `DB_POOL_SIZE` | no | `8` | Conexiones máximas del pool (1–64) |
| `DB_POOL_TIMEOUT_MS` | no | `2000` | Espera máxima para obtener conexión (100–60000 ms) |

El servidor escucha en el puerto **1235** (igual que el original).

## Compilar y ejecutar

```bash
cd ChatServer
cargo build --release
./target/release/lightchat-server
```

Debe ejecutarse con `ChatServer/` como directorio de trabajo para que lea `.env` (o exportar las variables de entorno). Para producción hay una unidad systemd de ejemplo en `ChatServer/chatserver.service`.

Aplicar el esquema:

```bash
./apply-schema.sh
# o directamente:
# mysql -h host -P 3306 -u user -p base < ChatServer/schema.sql
```

## Paridad con el servidor Java

El port reproduce la lógica del servidor Java **corregido** (rama `fix/connection-leak-concurrency`):

- **Pool acotado**: `sqlx::MySqlPool` con máximo 8 conexiones y timeout de adquisición de 2 s (equivalente a `DatabaseConnection`/`Sql.java`).
- **Sesiones**: una tarea Tokio por cliente con lector + escritor separados y un **outbox acotado** (512 mensajes). Si un cliente lento desborda su cola se le expulsa y se limpia su sesión.
- **Índice email → cliente** para entregas O(1), sin recorrer todos los clientes.
- **Broadcast coalescido**: `UPDATE_USERS_LIST` se difiere 50 ms y se envía con **una sola consulta** a todos los clientes logueados; los clientes sin login no reciben broadcast.
- **Eventos**: una única tarea con cola acotada de 1000 elementos persiste los eventos en `server_events` sin bloquear el hilo del cliente.
- **Limpieza TEMP**: al hacer logout o cerrarse la conexión se eliminan las conversaciones TEMP del usuario y se avisa con `DELETE_CHAT` a la otra parte.
- **Mismos DAO/SQL** para usuarios, mensajes, conversaciones, miembros, amistades, grupos, invitaciones y eventos.
- Respuestas y nombres de campo idénticos (comprobado con la sonda de protocolo: mismos tipos y mismas claves anidadas que el servidor Java para las 26 peticiones que cubren todo el protocolo).

## Rendimiento

Medido en el mismo laboratorio y con el mismo arnés que el servidor Java: MySQL 8.0.46 con `max_connections=10`, cgroup de **0,5 vCPU y 512 MiB** para el servidor, 200 usuarios de prueba y una ráfaga mixta de 200 clientes (login, listas de usuarios/amigos/grupos, historial directo y de grupo, envío directo y a grupo y logout = 1600 operaciones).

| Métrica (200 clientes) | Java original | Java corregido | **Rust** |
|---|---:|---:|---:|
| Clientes logueados a la vez | 9 / 200 | 200 / 200 | **200 / 200** |
| Operaciones OK | 18 / 1600 | 1600 / 1600 | **1600 / 1600** |
| Duración de la ráfaga | 22,86 s (incompleta) | 2,69 s | **1,10 s** |
| Hilos máximos del proceso | 215 | 27 | **2** |
| Memoria pico (RSS) | 141 MiB | 171 MiB | **10,3 MiB** |
| Conexiones MySQL de la app | hasta 10 (fuga) | 8 | **8** |

El detalle completo (barrido 1–200 clientes, latencias p50/p95 por operación y metodología) está en [`docs/rendimiento-rust.md`](docs/rendimiento-rust.md).

## Documentación

- [`docs/rendimiento-rust.md`](docs/rendimiento-rust.md): resultados, metodología y comparación Java vs Rust.
- `docs/documentacion-completa.md`, `docs/reporte-tecnico.md`, `docs/diagrama-secuencia.md`: documentación del sistema original (la lógica del servidor es la misma).
