# Parity vs tokio 1.55.0 — Step 1 (0.1.0)

Honest matrix. Counts are API-area rows below, not
upstream items: upstream `tokio/src` is 384 `.rs` files,
~112k lines (runtime/sync/time/task/io/net/fs/process/
signal). Step 1 covers a core slice of runtime/task/
time/sync only. **NOT parity, NOT 1.0 / NOT_READY.**

Legend: HAVE = behaviour present and CI-checked against
the real-Tokio oracle or counted cases; PARTIAL = shape
present with named divergences; MISSING = not present.

## HAVE (9)

| Area | Notes |
|---|---|
| spawn + await result | `tokio_spawn`, result via await/block_on |
| block_on | `tokio_block_on`, `tokio_runtime_block_on` |
| abort | prevents the task body completing (oracle-checked) |
| detach | dropping/detaching still delivers |
| yield_now | cooperative yield |
| sleep | ms durations, ordering oracle-checked |
| ready | immediately-ready future |
| select (2-way) | first ready wins, loser cancelled |
| Instant elapsed | monotonic ms, elapsed >= slept |

## PARTIAL (10)

| Area | Divergence |
|---|---|
| Runtime/Builder | current-thread only; multi-thread + worker_threads recorded, not honoured (`builder_workers_actual=1` vs oracle 4, asserted); enable_time/io recorded, not gating |
| JoinHandle | bare `KajDol`, no struct, no `is_finished`, abort consumes the handle (Tokio: `&self`) — TK1 |
| timeout | `-1` sentinel means elapsed *or* future returned -1 — TK4 |
| oneshot | i64 only; send returns code not value-in-Err; closed recv = -1 sentinel; multiple receivers not prevented |
| mpsc bounded | i64 only; bare cell handle, no Sender/Receiver split types; recv -1 sentinel; no `reserve`/permits, no unbounded |
| Notify | permit/FIFO notify_one/notify_waiters present; poll-sleep (1 ms) waiting (TK2), no `Notified` future type, no enable/pin registration |
| Mutex | i64 value only; explicit unlock, no RAII guard (TK3); fairness not guaranteed; no `into_inner`/`get_mut` |
| Semaphore | acquire/try/release/close; no permits RAII, no acquire_many, fairness not guaranteed |
| task values | scalar (i64) only everywhere; no generic payload (TK1) |
| waiting/wakeup | poll-sleep (1 ms), no parking/waker (TK2); wakeup cost differs |

## MISSING (12 areas, non-exhaustive)

- multi-thread scheduler, work stealing, `spawn_blocking`,
  `LocalSet`/`task_local!`, `JoinSet`, `coop` budget
- time: `interval`, `sleep_until`, `timeout_at`, paused
  clock / `start_paused`, `Instant` arithmetic types
- sync: `watch`, `broadcast`, `RwLock`, `Barrier`,
  `OnceCell`, `SetOnce`, `mpsc::unbounded`, `oneshot`
  generic payloads
- io: `AsyncRead`/`AsyncWrite`, `io::copy`, duplex,
  `BufReader`/`BufWriter`, stdin/stdout/stderr
- net: `TcpListener`/`TcpStream`, `UdpSocket`, Unix
  sockets, DNS lookup
- fs: async file/dir operations
- process: `Command`, child stdin/stdout
- signal: ctrl-c, unix signals
- runtime metrics, `Handle`, `EnterGuard`, blocking pool
- macros: `#[tokio::main]`, `select!`, `join!`, `pin!`
- tracing / `tokio-util` / `tokio-stream` / test utilities
- generic futures of non-scalar type, `Send` bounds

## Step 2 candidates

time interval/sleep_until/timeout_at; sync watch/
broadcast/RwLock/Barrier/OnceCell; JoinSet-style
collection, spawn_blocking, LocalSet semantics;
metrics-lite alive-task count. Each trimmed to what
released Pirbaba supports, omissions named first.
