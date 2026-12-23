# Changelog

## 0.11.0 — Step 11: wait-tick contention tuning + bench widening + UDP split halves (2026-12-23)

- sync/time waits: wait tick spin cut from up to 36
  ticks inside a 1 ms wall budget (clock_gettime +
  buffer alloc per tick) to 2 yields + 2 sleep(0),
  then 1 ms poll-sleep. Step 10's spawn_yield
  regression was spin thrash under 2,000-sender
  contention; pair handoffs need only a yield or two.
- bench widening: mutex_contention,
  semaphore_contention, udp_echo, oneshot_pingpong
  rows, checksums exact vs real Tokio (10/10).
- net: UdpSocket split halves (direction cells, kind
  TOKIO_IO_UDP in split/buffer layers, byte + buffer
  forms, wrong-direction -3, shutdown -3) — a
  documented extension: Tokio 1.55 UdpSocket has no
  split(), Arc sharing is the upstream shape and was
  oracle-checked for echo values. Multicast delivery
  scenario added (exact vs oracle; value not exposed
  by the compare script, delivery not claimed).
  tokio_io_buf_data accessor. 1:1:1 aliases.
- 6 new oracle scenarios (udp_split_echo,
  udp_split_buf, multicast_delivery,
  mutex_contention_wait, semaphore_contention_wait,
  oneshot_pingpong_wait); PARITY unchanged
  HAVE 16 / PARTIAL 32 / MISSING 6. No new compiler
  problem (TK16 not filed).
- Step 11 verdict: CI run 51299998996 green on
  3a1fbb2 (first run 51299697249 red only on oracle
  compile — Tokio has no set_multicast_if_v4, fixed
  via libc setsockopt in the oracle; Pirbaba job was
  green), PASS 538/538, run_tests 7/7, oracle
  128 exact + 1 divergence (129 scenarios), bench
  checksums exact 10/10. Bench before/after
  (docs/BENCH.md): spawn_yield 199 -> 102 ms
  recovered, mpsc 133 -> 71 ms, tcp_echo_byte
  11 -> 5 ms, yield_loop 12 -> 5 ms, tcp_echo_buf
  4 -> 3 ms, timer 53 -> 53 ms; new rows
  mutex_contention 108 ms, semaphore_contention
  55 ms, udp_echo 4 ms, oneshot_pingpong 17 ms
  (Tokio 0-1 ms on the new rows; contention rows are
  poll-sleep bound, TK2).

## 0.10.0 — Step 10: perf — bulk buffer io + adaptive wait tick + chunked copy (2026-12-23)

- io: bulk buffer forms — one read/recv or write/send
  syscall per chunk into/out of the caller io_buf for
  tcp/fs/fd/unix/split; duplex ring drain/fill in one
  sync pass; BufReader fill / BufWriter flush bulk;
  copy/copy_bidirectional chunked (8 KiB buffer).
- sync/time waits: adaptive wait tick at 50 wait sites
  (bounded yields + sleep(0) spins inside a 1 ms wall
  budget, then 1 ms poll-sleep; bounded so the Step 1
  yield-starvation hang cannot recur; paused-clock /
  child / signal waits keep plain sleep). TK2
  mitigation, not a waker API.
- 4 new oracle scenarios (bulk_tcp_buf, bulk_fs_buf,
  bulk_copy_chunk, wait_handoff_mpsc); no new API
  surface, PARITY unchanged HAVE 16 / PARTIAL 32 /
  MISSING 6. No new compiler problem (TK16 not filed).
- Step 10 verdict: CI run 51283480743 green on
  d732c01 (first run 51283302063 red only on a wrong
  fn name in cases; verdict check was then blocked by
  a GitHub API rate limit and resumed after reset),
  PASS 516/516, run_tests 7/7, oracle 122 exact + 1
  divergence, bench checksums exact 6/6. Bench
  before/after (docs/BENCH.md): tcp_echo_buf
  8110 -> 4 ms, tcp_echo_byte 325 -> 11 ms, mpsc
  430 -> 133 ms, yield_loop 16 -> 12 ms, timer
  53 -> 54 ms, spawn_yield 96 -> 199 ms regressed
  this run (wait-tick spin under contention).

## 0.9.0 — Step 9: UDP options/multicast + custom_flags/dir_all + env_remove/uid/gid + bench/stress (2026-12-23)

- net: `UdpSocket` options — broadcast, TTL,
  multicast TTL/loop/interface, join/leave multicast
  v4 (loopback interface, oracle-checked), recv/send
  buffer sizes + reuse addr/port (fd-level; Tokio
  exposes buffer/reuse via socket2, not UdpSocket),
  `bind_any` wildcard bind. Multicast datagram
  delivery is not asserted (kernel/route dependent).
- fs: `OpenOptions` `custom_flags` unix ext (OR-ed
  into open flags; O_TRUNC effect oracle-checked),
  `create_dir_all` (prefix mkdir, existing-dir ok) +
  `remove_dir_all` (recursive, lstat symlink-safe,
  re-reads large dirs), sync + async forms,
  oracle-checked nested create/remove.
- process: `env_remove` (deletes stored pair, records
  key, oracle-checked output) + `uid`/`gid` builders
  applied in the forked child (setgid then setuid;
  own-id spawn oracle-checked via `id -u`/`id -g`).
  No inherited environment exists to remove from
  (TK12 divergence kept).
- bench: `examples/bench` + oracle bench mode, same
  workloads (spawn/yield, yield loop, mpsc throughput,
  TCP echo byte vs buffer, timer), checksums asserted
  equal in CI, ratios printed per run in
  docs/BENCH.md with ms-resolution/noise limits — no
  perf claim beyond the measured run.
- stress: 200 spawned tasks, 100 mpsc + 50 oneshot
  channels, 2,000 messages through cap-8 mpsc,
  50-task mutex contention, all oracle-checked.
- Step 8 verdict was CI run 51281231311 green,
  PASS 432/432, oracle 108 exact + 1 divergence.
- Step 9 verdict: CI run 51282155278 green on
  b11e26b, PASS 509/509, run_tests 7/7, oracle 118
  exact + 1 divergence, bench checksums exact 6/6
  (measured table in docs/BENCH.md: yield 1.45x,
  poll-sleep-bound mpsc/TCP far slower, tcp_echo_buf
  8110 ms vs 1 ms — design cost, not hidden).

## 0.8.0 — Step 8: IPv6 DNS/TcpSocket v6 + fs permissions/metadata + start_paused + downgrade/read_line (2026-12-23)

- net: `lookup_host` IPv6 results (count, first into
  addr6 cell, new-cell and async forms, oracle-checked
  ::1 + localhost presence); `TcpSocket` v6
  (new/bind_addr/bind_loopback/listen/connect_addr/
  connect_loopback, reuse_addr/reuse_port/nodelay/
  only_v6 options, oracle echo-checked); TcpListener
  accept with peer addr filled into a caller addr4/
  addr6 cell (oracle-checked loopback + peer port).
- fs: `set_permissions` + file `set_permissions`
  (chmod/fchmod), metadata ext (permissions_mode,
  uid, gid, mtime sec/nsec, nlink, ino), OpenOptions
  unix `mode` ext (default 0o666); oracle-checked
  0o600 create + 0o640 set + metadata bits.
- runtime: `start_paused` builder wiring — runtime
  owns or injects a paused clock cell;
  `tokio_runtime_sleep`/`_timeout`/paused-interval
  run on it with auto-advance (oracle-checked vs
  `start_paused(true)`). Plain `tokio_sleep` stays
  real-time (no executor clock hook, TK13).
- sync: RwLock write-guard downgrade to read guard in
  place (oracle-checked); try/async upgrade as a
  documented extension (Tokio has no upgrade);
  Mutex poison-free semantics documented +
  `tokio_mutex_is_poisoned` always 0 (oracle-checked
  relock).
- io: `read_line` byte form into a caller io_buf +
  `Lines`/`next_line` stripping \n/\r\n, -1 at EOF
  (oracle-checked). No lekha/String result (TK10).
- Trimmed, not faked: SocketAddr type (packed cells,
  TK15), accept tuple return (TK1), custom_flags,
  Permissions/Metadata/SystemTime value types.
- No new Pirbaba problem: Step 8 hit only extensions
  of TK1/TK10/TK11/TK13/TK15 (TK15's IPv6 DNS +
  TcpSocket v6 and TK13's start_paused wiring are now
  partially addressed in cell shape); a no-new-problem
  note was sent to the creator chat.
- Step 7 verdict was CI run 51279632922 green,
  PASS 359/359, oracle 96 exact + 1 divergence.

## 0.7.0 — Step 7: fs OpenOptions/offset io + IPv6 + AsyncFd + owned guards + process env/cwd (2026-12-23)

- fs: `OpenOptions` builder (read/write/append/
  truncate/create/create_new, flags computed,
  sync + async open), offset `read_byte_at`/
  `write_byte_at`/`read_buf_at`/`write_buf_at`
  (pread/pwrite, position untouched), `set_len`,
  `sync_all`/`sync_data`, oracle-checked (offset io
  is the std FileExt shape; Tokio fs has none).
- net: IPv6 loopback `TcpListener`/`TcpStream` and
  `UdpSocket` shapes (`tcp6_`/`udp6_`), packed
  group addr cells, peer/local is_loopback + peer
  port, oracle echo-checked on ::1.
- io: `AsyncFd` shape — register raw fd + interest,
  readable/writable poll + async waits, `try_io`
  byte read/write, readiness bits, `into_fd`/
  close, pipe pair; oracle-checked vs real AsyncFd.
  Level-triggered poll only, no clear_ready (TK14).
- sync: owned-guard cells for Mutex/RwLock/
  Semaphore — `lock_owned`/`read_owned`/
  `write_owned`/`acquire_owned` (+many) and `try_`
  variants, write-through `set_value`, explicit
  release with double-release protection,
  oracle-checked. Not RAII (TK3/TK9).
- process: `Command` env pairs (<= 4 borrowed
  "KEY=VALUE" literals) + `env_clear` +
  `current_dir`, oracle-checked (env + cwd output
  sum); bad cwd exits 127.
- Trimmed, not faked: OpenOptions mode/custom_flags,
  SocketAddr type / IPv6 DNS / TcpSocket v6 (TK15),
  AsyncFd clear_ready/edge readiness (TK14), RAII
  guards, env_remove/envs/uid/gid.
- New Pirbaba problems TK14-TK15 logged for the
  creator chat.
- Step 6 verdict was CI run 51278440754 green,
  PASS 274/274, oracle 90 exact + 1 divergence.

## 0.6.0 — Step 6: buffer io + split halves + socket options/addr + paused clock + fs rename/copy/symlink (2026-12-23)

- io: caller-buffer forms `read_buf`/`try_read_buf`/
  `read_exact_buf` (target length)/`read_to_end_buf`
  (capped at buffer capacity)/`write_buf`/
  `write_all_buf` over tcp/fs/duplex/fd/unix/split,
  oracle-checked; split halves for tcp/unix/duplex
  (direction-tagged cells, wrong-direction -3,
  write-half shutdown EOF), oracle echo-checked.
- net: peer/local addr packed IPv4; `TcpSocket`
  new/bind/connect with nodelay/keepalive/reuse_addr/
  linger/recv+send buffer size options set+get,
  oracle-checked (buffer sizes >= asserted, kernel
  doubles them).
- time: paused clock cell — pause/resume/advance/
  auto-advance, paused sleep/interval/timeout,
  oracle-checked against real Tokio test-util pause;
  plain sleep/interval/timeout stay real-time (no
  executor clock hook, TK13).
- fs: rename/copy/hard_link/symlink/read_link/
  symlink_metadata/try_exists/canonicalize into a
  caller buffer (/proc/self/fd readlink),
  oracle-checked.
- Trimmed, not faked: AsyncRead/AsyncWrite/ReadBuf
  traits, owned split-half fd refcount, growable
  read_to_end, start_paused builder, IPv6.
- New Pirbaba problem TK13 logged for the creator
  chat.
- Step 5 verdict was CI run 51277037728 green,
  PASS 214/214, oracle 74 exact + 1 divergence.

## 0.5.0 — Step 5: process + signal + stdio/copy_bidirectional + Unix/DNS + acquire_many (2026-12-23)

- process: `Command`/`Child` over fork/execve/wait4 —
  fixed argv (<= 4 borrowed lekha args), piped
  stdin/stdout/stderr byte io, wait/try_wait/kill
  (SIGKILL)/kill_signal/id/kill_on_drop explicit,
  oracle-checked (true/false/echo/cat/stderr/kill);
  empty env, spawn failure exits 127 (TK11/TK12).
- signal: unix signal streams + ctrl_c/terminate
  handles via signalfd, raise-to-self, oracle-checked
  SIGUSR1/SIGTERM; creating a stream blocks the signal
  process-wide (divergence, TK11).
- io: stdin/stdout/stderr fd handles,
  `copy_bidirectional` over tcp/fs/duplex/fd/unix byte
  layer with EOF shutdown propagation, oracle-checked.
- net: `UnixListener`/`UnixStream` byte io
  (oracle echo-checked); `lookup_host` via getaddrinfo
  FFI, first IPv4 + count (oracle-checked localhost),
  blocking on executor (TK11).
- sync: `Semaphore` acquire_many/try_acquire_many/
  add_permits/forget_permits, oracle-checked.
- Trimmed, not faked: Command env/cwd builders,
  abstract unix sockets, IPv6 DNS, AsyncRead/
  AsyncWrite traits, permit RAII (TK3).
- New Pirbaba problems TK11-TK12 logged for the
  creator chat.
- Step 4 verdict was CI run 51275591603 green,
  PASS 170/170, oracle 60 exact + 1 divergence.

## 0.4.0 — Step 4: UDP + duplex/copy/bufio + fs dir/metadata + cancellation hardening (2026-12-23)

- net: `UdpSocket` byte datagrams (bind/send_to/
  recv_from/connect/send/recv, try_recv would-block,
  peer recorded, readable/writable poll), oracle
  echo-checked; buffer send/recv are try_ sync only
  (async form exceeds the TK8 param cap).
- io: bounded duplex pair (shutdown EOF, close drops
  read side), `io::copy` over tcp/fs/duplex byte
  layer, `BufReader`/`BufWriter` + flush,
  oracle-checked.
- fs: create_dir/remove_dir, read_dir (count, entry
  name bytes/len/type, contains), metadata
  size/mode/is_dir/is_file, oracle-checked; entry
  names are byte access, not lekha values (TK10).
- sync cancellation hardening: aborting a
  mutex/semaphore/mpsc-recv/notify waiter loses no
  wakeup/permit (oracle-checked); Notify/Barrier
  register+cancel tickets with cancelled-ticket FIFO
  skip and a drop guard across the wait (TK9).
- Trimmed, not faked: AsyncRead/AsyncWrite traits,
  copy_bidirectional, UDP options, mutex/semaphore
  fairness guarantee (TK2).
- New Pirbaba problems TK9-TK10 logged for the
  creator chat.
- Step 3 verdict was CI run 51273656291 green,
  PASS 126/126, oracle 49 exact + 1 divergence.

## 0.3.0 — Step 3: io readiness + sync/time deepening (2026-12-23)

- net: `TcpListener`/`TcpStream` byte io (loopback
  bind/accept/connect, try_read would-block,
  readable/writable poll, shutdown_write), oracle
  echo-checked; fs: `File` create/open/read/write
  byte, size, seek, remove, oracle roundtrip-checked.
  Own raw-syscall fds — std net/fs blocking-only (TK7).
- mpsc unbounded (growable ring), bounded
  reserve/try_reserve/send_reserved, sender/receiver
  counts (receiver_clone is a documented divergence:
  Tokio mpsc has one Receiver).
- broadcast subscribe/receiver-count, send returns
  receiver count, lagged recv -2, closed recv -1;
  watch `wait_for`/`mark_seen`; interval
  MissedTickBehavior Burst (default)/Delay/Skip;
  timeout elapsed-flag form.
- Trimmed, not faked: UdpSocket/DNS/Unix, AsyncRead/
  AsyncWrite buffers, abort-handle is_finished (TK1).
- New Pirbaba problem TK7 logged for the creator chat.
- Step 2 verdict was CI run 51271082608 green,
  PASS 86/86, oracle 37 exact + 1 divergence.

## 0.2.0 — Step 2: time + sync widening (2026-12-23)

- time: `interval` (first tick immediate, missed ticks
  skipped), `sleep_until`, `timeout_at`.
- sync: `watch`, `broadcast` (lag counted), `RwLock`,
  `Barrier` (one leader), `OnceCell`.
- `LocalSet` handle, metrics-lite counted
  spawn/block_on/abort.
- Trimmed, not faked: `spawn_blocking` (TK6) and
  `JoinSet` (TK1) — see docs/PARITY.md.
- Cases and oracle scenarios widened accordingly;
  Step 1 verdict was CI run 51270319119 green,
  PASS 53/53, oracle 23 exact + 1 divergence.
- New Pirbaba problem TK6 logged for the creator chat.

## 0.1.0 — Step 1 core (2026-12-23)

First slice of the Tokio 1.55.0 copy in Pirbaba, on
released Pirbaba 0.13.1. NOT parity, NOT 1.0.

- Runtime/Builder handles (current-thread actual;
  multi-thread request recorded, not honoured).
- spawn/block_on/abort/detach over the Pirbaba stackless
  executor; yield_now/sleep/ready/timeout/select2 in ms.
- Instant now/elapsed via raw clock_gettime (TK5).
- sync: oneshot, bounded mpsc with sender-count close,
  Notify (permit, FIFO notify_one, notify_waiters),
  Mutex over i64 with explicit unlock, Semaphore.
- English API + Banglish/Bangla aliases (1:1:1).
- Counted in-binary cases, demo, consumer, and a
  real-Tokio =1.55.0 differential oracle in CI
  (23 scenarios, 1 asserted divergence).
- Pirbaba problems TK1-TK5 logged in
  docs/PIRBABA_PROBLEMS.md for the creator chat.
