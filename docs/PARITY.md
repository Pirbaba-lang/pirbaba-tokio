# Parity vs tokio 1.55.0 — Step 2 (0.2.0)

Honest matrix. Counts are API-area rows below, not
upstream items: upstream `tokio/src` is 384 `.rs` files,
~112k lines (runtime/sync/time/task/io/net/fs/process/
signal). Steps 1-2 cover a core slice of runtime/task/
time/sync only. **NOT parity, NOT 1.0 / NOT_READY.**

Legend: HAVE = behaviour present and CI-checked against
the real-Tokio oracle or counted cases; PARTIAL = shape
present with named divergences; MISSING = not present.

Step 1 verdict: CI run 51270319119 green on 53ed015,
Pirbaba 0.13.1, cases PASS 53/53, run_tests 6/6,
oracle 23 scenarios exact + 1 asserted divergence
(24 total).

## HAVE (13)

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
| sleep_until | deadline ms, oracle-checked |
| Barrier | exactly one leader, all released |
| OnceCell wait | yields value once set (SetOnce-shaped; tokio OnceCell itself has no wait) |
| LocalSet spawn/run_until | current-thread (only semantics available) |

## PARTIAL (16)

| Area | Divergence |
|---|---|
| Runtime/Builder | current-thread only; multi-thread + worker_threads recorded, not honoured (`builder_workers_actual=1` vs oracle 4, asserted); enable_time/io recorded, not gating |
| JoinHandle | bare `KajDol`, no struct, no `is_finished`, abort consumes the handle (Tokio: `&self`) — TK1 |
| timeout / timeout_at | `-1` sentinel means elapsed *or* future returned -1 — TK4 |
| interval | first tick immediate; missed ticks skipped, not Tokio's default Burst; ms only |
| oneshot | i64 only; send returns code not value-in-Err; closed recv = -1 sentinel; multiple receivers not prevented |
| mpsc bounded | i64 only; bare cell handle, no Sender/Receiver split types; recv -1 sentinel; no `reserve`/permits, no unbounded |
| watch | i64 only; seen-version user-held; no Sender/Receiver types, no `borrow_and_update` marking |
| broadcast | i64 only; cursor user-held; lag counted; no Receiver type, closed recv = -1 sentinel |
| Notify | permit/FIFO notify_one/notify_waiters present; poll-sleep (1 ms) waiting (TK2), no `Notified` future type |
| Mutex | i64 value only; explicit unlock, no RAII guard (TK3); fairness not guaranteed |
| RwLock | i64 only; explicit unlocks; fairness/writer-preference not guaranteed |
| Semaphore | acquire/try/release/close; no permits RAII, no acquire_many |
| OnceCell | i64 only; get_or_init takes value, not closure; no `get_mut`/take |
| metrics | counted spawn/block_on/abort only; uncounted spawn invisible; no per-worker metrics |
| task values | scalar (i64) only everywhere; no generic payload (TK1) |
| waiting/wakeup | poll-sleep (1 ms), no parking/waker (TK2); wakeup cost differs |

## MISSING (10 areas, non-exhaustive)

- multi-thread scheduler, work stealing, `spawn_blocking`
  (inexpressible with user closure, TK6), `JoinSet`
  (cannot store tasks, TK1), `task_local!`, `coop` budget
- time: paused clock / `start_paused`, `Instant`/
  `Duration` types, `MissedTickBehavior::Burst/Delay`
- sync: `SetOnce` as distinct type, `mpsc::unbounded`,
  generic payloads, `OwnedMutexGuard` etc.
- io: `AsyncRead`/`AsyncWrite`, `io::copy`, duplex,
  `BufReader`/`BufWriter`, stdin/stdout/stderr
- net: `TcpListener`/`TcpStream`, `UdpSocket`, Unix
  sockets, DNS lookup
- fs: async file/dir operations
- process: `Command`, child stdin/stdout
- signal: ctrl-c, unix signals
- runtime `Handle`, `EnterGuard`, blocking pool
- macros: `#[tokio::main]`, `select!`, `join!`, `pin!`;
  tracing / `tokio-util` / `tokio-stream` / test utilities

## Step 3 candidates

io readiness over Pirbaba net/fs std if expressible;
mpsc unbounded + reserve; watch/broadcast receiver
handles if TK1 moves; JoinSet/spawn_blocking only if
TK1/TK6 are fixed upstream — otherwise deepen sync/time
correctness (fairness, cancellation-while-waiting).
