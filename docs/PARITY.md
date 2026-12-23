# Parity vs tokio 1.55.0 — Step 3 (0.3.0)

Honest matrix. Counts are API-area rows below, not
upstream items: upstream `tokio/src` is 384 `.rs` files,
~112k lines (runtime/sync/time/task/io/net/fs/process/
signal). Steps 1-3 cover runtime/task/time/sync core
plus a byte-io net/fs slice. **NOT parity, NOT 1.0 /
NOT_READY.**

Legend: HAVE = behaviour present and CI-checked against
the real-Tokio oracle or counted cases; PARTIAL = shape
present with named divergences; MISSING = not present.

Step 1 verdict: CI run 51270319119 green on 53ed015,
cases PASS 53/53, oracle 23 exact + 1 divergence.
Step 2 verdict: CI run 51271082608 green on 9dcd9a4,
cases PASS 86/86, oracle 37 exact + 1 divergence.

## HAVE (15)

| Area | Notes |
|---|---|
| spawn + await result | `tokio_spawn`, result via await/block_on |
| block_on | `tokio_block_on`, `tokio_runtime_block_on` |
| abort | prevents the task body completing (oracle-checked); no abort-handle `is_finished` (TK1) |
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
| timeout elapsed flag | `tokio_timeout_with_elapsed` distinguishes elapsed from a future returning -1 (oracle-checked) |
| watch wait_for | waits for a target value, closed yields -1 (oracle-checked) |

## PARTIAL (18)

| Area | Divergence |
|---|---|
| Runtime/Builder | current-thread only; multi-thread + worker_threads recorded, not honoured (`builder_workers_actual=1` vs oracle 4, asserted); enable_time/io recorded, not gating |
| JoinHandle | bare `KajDol`, no struct, no `is_finished`, abort consumes the handle (Tokio: `&self`) — TK1 |
| timeout / timeout_at | plain form `-1` sentinel means elapsed *or* future returned -1 — TK4 (flag form above fixes it) |
| interval | first tick immediate; MissedTickBehavior Burst (default)/Delay/Skip; ms only |
| oneshot | i64 only; send returns code not value-in-Err; closed recv = -1 sentinel; multiple receivers not prevented |
| mpsc bounded | i64 only; bare cell, no Sender/Receiver split; reserve/try_reserve/send_reserved + sender count present; `receiver_clone`/count is a divergence (Tokio mpsc has one Receiver); recv -1 sentinel |
| mpsc unbounded | i64 only; growable ring, sender-count close; no WeakSender |
| watch | i64 only; seen-version user-held; no Sender/Receiver types, no `borrow_and_update` marking |
| broadcast | i64 only; cursor user-held; send returns receiver count, subscribe/drop counted, lagged recv = -2, closed recv = -1; no Receiver type |
| Notify | permit/FIFO notify_one/notify_waiters present; poll-sleep (1 ms) waiting (TK2), no `Notified` future type |
| Mutex | i64 value only; explicit unlock, no RAII guard (TK3); fairness not guaranteed |
| RwLock | i64 only; explicit unlocks; fairness/writer-preference not guaranteed |
| Semaphore | acquire/try/release/close; no permits RAII, no acquire_many |
| OnceCell | i64 only; get_or_init takes value, not closure; no `get_mut`/take |
| metrics | counted spawn/block_on/abort only; uncounted spawn invisible; no per-worker metrics |
| net TcpListener/TcpStream | loopback bind/accept/connect, byte read/write, try_read would-block, readable/writable poll, shutdown_write (oracle echo-checked); byte-at-a-time, connect blocking-then-nonblock, raw syscalls (TK7); no peer addr, no split halves |
| fs File | create/open/read/write byte, size, seek, remove (oracle roundtrip-checked); byte-at-a-time, no dir ops/metadata types, raw syscalls (TK7) |
| task values + waiting | scalar (i64) only everywhere (TK1); poll-sleep (1 ms), no parking/waker (TK2) |

## MISSING (8 areas, non-exhaustive)

- multi-thread scheduler, work stealing, `spawn_blocking`
  (inexpressible with user closure, TK6), `JoinSet`
  (cannot store tasks, TK1), `task_local!`, `coop` budget
- time: paused clock / `start_paused`, `Instant`/
  `Duration` types
- sync: `SetOnce` as distinct type, generic payloads,
  `OwnedMutexGuard` etc., WeakSender
- io: `AsyncRead`/`AsyncWrite` buffer traits, `io::copy`,
  duplex, `BufReader`/`BufWriter`, stdin/stdout/stderr
- net: `UdpSocket`, Unix sockets, DNS lookup, IPv6
- process: `Command`, child stdin/stdout
- signal: ctrl-c, unix signals
- runtime `Handle`, `EnterGuard`, blocking pool;
  macros `#[tokio::main]`/`select!`/`join!`/`pin!`;
  tracing / `tokio-util` / `tokio-stream` / test utilities

## Step 4 candidates

UdpSocket + io duplex/copy over the Step 3 fd layer;
fs dir listing + metadata; sync fairness/cancellation-
while-waiting hardening; JoinSet/spawn_blocking only if
TK1/TK6 move upstream.
