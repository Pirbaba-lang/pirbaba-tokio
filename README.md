# pirbaba-tokio

A copy of [tokio](https://github.com/tokio-rs/tokio) (the
async runtime for Rust, v1.55.0) written in
[Pirbaba](https://github.com/Pirbaba-lang/pirbaba-lang).
Independent reimplementation for Pirbaba dogfooding;
behaviour / API-shape copy with attribution, no Rust
source copied, not affiliated with the Tokio project.
Every compiler/std problem hit is logged in
[docs/PIRBABA_PROBLEMS.md](docs/PIRBABA_PROBLEMS.md) and
forwarded to the Pirbaba creator chat.

**Status: Step 10 (package 0.10.0, requires Pirbaba
>= 0.13.1; 1.0 verdict NOT_READY, see
[docs/PARITY.md](docs/PARITY.md)).** NOT parity. Pirbaba
0.13.1 already ships a stackless executor, so Step 1 is a
Tokio-shaped facade over it:

- `Runtime` / `Builder` handles (current-thread actual;
  a multi-thread request is recorded, not honoured)
- `tokio_spawn` / `tokio_block_on` / `tokio_abort` /
  `tokio_detach` (the `KajDol` itself is the handle —
  no `JoinHandle<T>` struct is expressible, TK1)
- `tokio_yield_now` / `tokio_sleep` / `tokio_ready` /
  `tokio_timeout` / `tokio_select2`, durations in
  milliseconds
- `tokio_instant_now_ms` / `tokio_elapsed_ms`
  (monotonic clock via raw `clock_gettime` syscall, TK5)
- sync: oneshot, bounded mpsc (sender-count close),
  `Notify` (permit + FIFO `notify_one` +
  `notify_waiters`), `Mutex` over a `songkhya` value
  (explicit unlock, no RAII guard, TK3), `Semaphore`
- Step 2: `interval` / `sleep_until` / `timeout_at`;
  `watch`, `broadcast` (lag counted), `RwLock`,
  `Barrier`, `OnceCell`; `LocalSet` handle and
  metrics-lite counters. Trimmed honestly:
  `spawn_blocking` with a user closure is inexpressible
  (TK6) and a `JoinSet` cannot store tasks (TK1) —
  neither is faked
- Step 3: net `TcpListener`/`TcpStream` byte io
  (loopback bind/accept/connect, try_read would-block,
  readable/writable poll) and fs `File` byte io over own
  raw-syscall fds (std net/fs are blocking-only, TK7);
  mpsc unbounded + reserve/try_reserve + counts;
  broadcast subscribe/lag/close, watch `wait_for`,
  interval MissedTickBehavior Burst/Delay/Skip, timeout
  elapsed-flag form
- Step 4: net `UdpSocket` byte datagrams
  (bind/send_to/recv_from/connect/send/recv, peer
  recorded); io duplex pair + `io::copy` over the
  tcp/fs/duplex byte layer + `BufReader`/`BufWriter`;
  fs dir listing + metadata + create/remove dir;
  cancellation hardening — aborting a
  mutex/semaphore/mpsc/notify waiter loses no
  wakeup/permit (oracle-checked), notify/barrier
  register+cancel tickets
- Step 5: process `Command`/`Child` (fixed argv,
  piped stdin/stdout/stderr, wait/try_wait/kill),
  signal streams + ctrl-c handle via signalfd,
  io stdin/stdout/stderr + `copy_bidirectional`,
  net `UnixListener`/`UnixStream` + `lookup_host`
  (getaddrinfo FFI), sync `Semaphore`
  acquire_many/try_acquire_many (TK11/TK12)
- Step 6: io caller-buffer read/write forms
  (`read_buf`/`read_exact_buf`/`read_to_end_buf`
  capped/`write_all_buf`) + tcp/unix/duplex split
  halves; net peer/local addr + `TcpSocket` options
  (nodelay/keepalive/reuse/linger/buffer sizes);
  time paused clock cell (pause/advance/auto-advance,
  paused sleep/interval/timeout — plain sleep stays
  real-time, TK13); fs rename/copy/hard_link/
  symlink/read_link/canonicalize
- Step 7: fs `OpenOptions` builder + offset
  pread/pwrite byte/buffer io + `set_len`/
  `sync_all`/`sync_data`; net IPv6 loopback
  Tcp/Udp (packed group addr cells, TK15); io
  `AsyncFd` shape (interest, readiness poll,
  `try_io` byte ops — level-triggered, no
  clear_ready, TK14); sync owned-guard cells for
  Mutex/RwLock/Semaphore (explicit release,
  double-release protection, not RAII); process
  `Command` env pairs + `env_clear` +
  `current_dir` (borrowed literals, TK12)
- Step 8: `lookup_host` IPv6 results + `TcpSocket`
  v6 bind/connect/options/listen + accept with peer
  addr cell; fs `set_permissions` + metadata ext
  (uid/gid/mtime/nlink/ino) + `OpenOptions` mode;
  runtime `start_paused` builder wiring to the paused
  clock cell (runtime sleep/timeout/interval forms;
  plain sleep stays real-time, TK13); RwLock guard
  downgrade (+ try/async upgrade extension, not a
  Tokio API) and Mutex poison-free semantics; io
  `read_line`/`Lines` byte form over `BufReader`
- Step 9: `UdpSocket` options (broadcast, TTL,
  multicast join/leave + ttl/loop/interface on the
  loopback interface, recv/send buffer sizes, reuse
  addr/port — buffer/reuse are fd-level, Tokio exposes
  them via socket2; multicast datagram delivery is
  not asserted); fs `OpenOptions` `custom_flags`
  unix ext + `create_dir_all`/`remove_dir_all`
  (recursive, symlink-safe); process `env_remove` +
  `uid`/`gid` builders; bench harness vs real Tokio
  (`examples/bench`, [docs/BENCH.md](docs/BENCH.md) —
  checksums asserted, ratios measured per CI run, no
  perf claim) + stress cases (200 tasks, 150 channels,
  2,000-msg mpsc, 50-task mutex)
- English API names with Banglish + Bangla aliases
  (1:1:1), values carried are `songkhya` (i64) only

Waiting is cooperative poll-sleep (1 ms): Pirbaba 0.13.1 has no
user-visible poll/waker API (TK2), so a waiting task
re-checks its cell after each yield instead of parking
like Tokio. Observable results are checked against real
Tokio; wakeup cost is not Tokio's.

## Verify

CI is the only judge (no local builds): GitHub Actions
installs released Pirbaba 0.13.1, builds demo + consumer
+ bench + counted in-binary cases, diffs 119 scenario
lines against a real-Tokio `=1.55.0` oracle
(`tools/oracle`, CI only, not shipped), and runs the
bench workloads on both sides with checksum equality
asserted. One divergence is asserted explicitly:
`builder_workers_actual` is 1 here, 4 in real Tokio.

## Licence

MIT; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
Upstream reference: tokio 1.55.0 @ 5fb19a83,
Copyright (c) Tokio Contributors.
