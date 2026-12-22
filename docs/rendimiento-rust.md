# Rendimiento Java vs Rust (LightChat)

Comparación en el mismo laboratorio, con el mismo cliente de pruebas, los mismos datos y el mismo perfil de recursos. El objetivo es aislar el efecto **del lenguaje/runtime**: el servidor Rust es un port 1:1 del servidor Java corregido (misma lógica, mismo protocolo, mismo pool de 8 conexiones).

## Metodología

- **Laboratorio**: MySQL 8.0.46 con `max_connections=10`, servidor bajo cgroup `CPUQuota=50%` y `MemoryMax=512M` (0,5 vCPU y 512 MiB).
- **Servidores comparados**:
  - *Antes*: Java original (`main`, JDK 21 Temurin).
  - *Java corregido*: rama `fix/connection-leak-concurrency` (pool de 8 conexiones, timeout 2 s, outbox acotado, broadcast coalescido, hilos virtuales, JDK 21 con `-Xmx128m`).
  - *Rust*: este repositorio, compilado en `--release` con `rustc 1.100.1` (tokio multi-hilo con 1 CPU visible, sqlx/MySQL, pool de 8 conexiones y timeout 2 s).
- **Datos**: 200 usuarios `u001…u200`, 2 grupos con historial y amistades.
- **Carga**: ráfaga de N clientes simultáneos; cada cliente hace login, lista de usuarios, lista de amigos, lista de grupos, historial directo, envío directo, historial de grupo, envío a grupo y logout (8 operaciones por cliente, 1600 con 200 clientes). El arnés y los datos son idénticos para los tres servidores.
- **Muestra**: barrido para N ∈ {1, 5, 10, 20, 50, 100, 200}. Los valores de la tabla son los del JSON del arnés.

## Resultado principal (200 clientes)

| Métrica | Java original | Java corregido | Rust |
|---|---:|---:|---:|
| Clientes logueados a la vez | 9 / 200 | 200 / 200 | **200 / 200** |
| Operaciones OK | 18 / 1600 | 1600 / 1600 | **1600 / 1600** |
| Duración total | 22,86 s (incompleta) | 2,69 s | **1,10 s** |
| Hilos máximos del servidor | 215 | 27 | **2** |
| Memoria pico (RSS) | 141 MiB | 171 MiB | **10,3 MiB** |
| Pico de conexiones MySQL de la app | 9–10 (fuga) | 8 | **8** |
| Errores `Too many connections` | 2107 | 0 | **0** |

## Barrido completo

| Clientes | Logueados (orig / Java / Rust) | Ops OK (orig / Java / Rust) | Duración s (orig / Java / Rust) | Hilos pico (orig / Java / Rust) | RSS MiB (orig / Java / Rust) |
|---:|---|---|---|---|---|
| 1 | 1 / 1 / 1 | 7 / 8 / 8 | 3,94 / 0,99 / 0,86 | 18 / 26 / 2 | 81 / 80 / 5,0 |
| 5 | 5 / 5 / 5 | 14 / 40 / 40 | 18,91 / 0,98 / 0,82 | 22 / 27 / 2 | 84 / 88 / 5,1 |
| 10 | 7 / 10 / 10 | 17 / 80 / 80 | 21,81 / 1,01 / 0,82 | 27 / 27 / 2 | 87 / 91 / 5,2 |
| 20 | 9 / 20 / 20 | 18 / 160 / 160 | 21,81 / 1,15 / 0,84 | 37 / 26 / 2 | 88 / 97 / 5,6 |
| 50 | 9 / 50 / 50 | 18 / 400 / 400 | 21,82 / 1,23 / 0,87 | 67 / 26 / 2 | 95 / 115 / 6,4 |
| 100 | 9 / 100 / 100 | 18 / 800 / 800 | 21,82 / 2,22 / 0,95 | 117 / 27 / 2 | 111 / 139 / 7,5 |
| 200 | 9 / 200 / 200 | 18 / 1600 / 1600 | 22,86 / 2,69 / 1,10 | 215 / 27 / 2 | 141 / 170 / 10,3 |

## Latencia por operación con 200 clientes (ms)

| Operación | Java p50 | Rust p50 | Java p95 | Rust p95 |
|---|---:|---:|---:|---:|
| Login | 107,8 | 7,8 | 134,4 | 15,9 |
| Lista de usuarios | 32,1 | 25,5 | 52,2 | 40,7 |
| Lista de amigos | 161,2 | 55,1 | 188,0 | 77,8 |
| Lista de grupos | 26,6 | 16,5 | 39,4 | 50,2 |
| Historial directo | 50,0 | 13,2 | 52,8 | 22,7 |
| Envío directo* | 0,1 | 2,0 | 0,5 | 11,7 |
| Historial de grupo | 248,5 | 88,4 | 253,6 | 96,8 |
| Envío a grupo* | 0,0 | 0,0 | 0,2 | 0,1 |
| Logout | 137,6 | 3,3 | 145,9 | 17,4 |

\* `send_*` mide solo el encolado local en el cliente: el protocolo no tiene acuse de entrega, así que no refleja el trabajo real del servidor.

## Lectura de los resultados

- **Memoria**: es la diferencia más clara atribuible al runtime. La JVM arranca en ~81 MiB de RSS y llega a 171 MiB con 200 clientes; el binario Rust va de 5,0 a 10,3 MiB (~16× menos).
- **Hilos**: Rust usa 2 hilos de sistema (workers de Tokio para 1 CPU visible); Java corregido se queda en 27 hilos (virtuales + pool de eventos/scheduler); el original llegaba a 215 hilos nativos.
- **Tiempo total y latencias**: Rust completa la ráfaga de 200 clientes en 1,10 s frente a 2,69 s de Java corregido (~2,4× más rápido). Las mayores ganancias están en login, logout e historiales, donde el coste de JVM/GC y de cambio de contexto pesa más. En `fetch_groups` y `send_direct*` la cola p95 de esta muestra favorece ligeramente a Java; `send_*` no es representativo por el motivo indicado.
- **Techo de conexiones**: ambos servidores corregidos usan como máximo 8 conexiones del pool y 0 errores `Too many connections`; el original se queda bloqueado en ~9 clientes y 18/1600 operaciones.

## Reproducir

En el laboratorio local `/tmp/opencode/lightchat-lab`:

```bash
# MySQL + datos + servidor Rust
./start_mysql.sh && python3 db/db_admin.py reset && ./run_rust_server.sh
# Ráfaga de 200 clientes
python3 harness/burst200.py --clients 200 --tag rust-200 --op-timeout 3
# Barrido completo (baseline, fixed, rust) y dashboard
python3 harness/run_sweep.py
python3 harness/make_report.py
```

Los JSON crudos del barrido quedan en `logs/burst200_sweep-{baseline,fixed,rust}-<N>.json` y el dashboard en `/home/zihowl/lightchat-performance/index.html`.
