# Parity vs tokio 1.55.0 — Step 11 (0.11.0)

Honest matrix. Counts are API-area rows below, not
upstream items: upstream `tokio/src` is 384 `.rs` files,
~112k lines (runtime/sync/time/task/io/net/fs/process/
signal). Steps 1-11 cover runtime/task/time/sync core
plus byte-io net/fs/duplex, process, signal, unix, DNS
(IPv4 + IPv6 results), buffer io, split halves, socket
options/addr, paused clock + start_paused builder
wiring, fs rename/copy/symlink/OpenOptions/offset io/
permissions/metadata ext, IPv6 loopback + TcpSocket
v6, AsyncFd shape, owned-guard cells with RwLock
downgrade, process env/cwd, read_line/lines,
accept-with-peer-addr, UDP options/multicast,
custom_flags, dir_all recursion, env_remove/uid/gid,
bench-vs-Tokio and stress slices, wait-tick contention
tuning, UDP split halves (extension — Tokio UdpSocket
has no split). **NOT parity, NOT 1.0 /
NOT_READY.**

Legend: HAVE = behaviour present and CI-checked against
the real-Tokio oracle or counted cases; PARTIAL = shape
present with named divergences; MISSING = not present.

Step 1 verdict: CI run 51270319119 green on 53ed015,
cases PASS 53/53, oracle 23 exact + 1 divergence.
Step 2 verdict: CI run 51271082608 green on 9dcd9a4,
cases PASS 86/86, oracle 37 exact + 1 divergence.
cases PASS 126/126, oracle 49 exact + 1 divergence.
Step 4 verdict: CI run 51275591603 green on 3edaa11,
cases PASS 170/170, oracle 60 exact + 1 divergence.
Step 5 verdict: CI run 51277037728 green on 8d1682e,
cases PASS 214/214, oracle 74 exact + 1 divergence.
Step 6 verdict: CI run 51278440754 green on a49794f,
cases PASS 274/274, oracle 90 exact + 1 divergence.
Step 7 verdict: CI run 51279632922 green on 4e289b3,
cases PASS 359/359, oracle 96 exact + 1 divergence.
Step 8 verdict: CI run 51281231311 green on 48f0e5c,
cases PASS 432/432, oracle 108 exact + 1 divergence.
Step 9 verdict: CI run 51282155278 green on b11e26b,
cases PASS 509/509, run_tests 7/7, oracle 118 exact
+ 1 divergence (119 scenarios), bench checksums
exact 6/6 (docs/BENCH.md measured table).
Step 10 verdict (perf, no new surface): CI run
51283480743 green on d732c01, cases PASS 516/516,
run_tests 7/7, oracle 122 exact + 1 divergence
(123 scenarios), bench checksums exact 6/6;
tcp_echo_buf 8110 -> 4 ms, mpsc 430 -> 133 ms,
spawn_yield 96 -> 199 ms regressed (docs/BENCH.md).
Step 11 verdict: CI run 51299998996 green on
3a1fbb2 (first run 51299697249 red only on oracle
compile: Tokio has no set_multicast_if_v4, fixed via
libc setsockopt in the oracle), cases PASS 538/538,
run_tests 7/7, oracle 128 exact + 1 divergence
(129 scenarios), bench checksums exact 10/10;
spawn_yield 199 -> 102 ms recovered, mpsc
133 -> 71 ms, new contention/udp/oneshot bench rows
(docs/BENCH.md). PARITY recount unchanged
HAVE 16 / PARTIAL 32 / MISSING 6 (UDP split widens
the UdpSocket/split PARTIAL rows; multicast delivery
scenario agreed exactly, value not exposed by the
compare script so delivery is not claimed).

## HAVE (16)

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
| cancellation while waiting | abort a mutex/semaphore/mpsc-recv/notify waiter: no lost wakeup/permit leak (oracle-checked); notify/barrier also expose explicit register+cancel (barrier cancel is a divergence — Tokio Barrier::wait is not cancel-safe) |

## PARTIAL (32)

| Area | Divergence |
|---|---|
| Runtime/Builder | current-thread only; multi-thread + worker_threads recorded, not honoured (`builder_workers_actual=1` vs oracle 4, asserted); enable_time/io recorded, not gating; start_paused builder wiring: runtime owns/injects a paused clock cell, runtime_sleep/timeout/paused-interval run on it with auto-advance (oracle-checked vs start_paused(true)); plain tokio_sleep stays real-time (TK13) |
| JoinHandle | bare `KajDol`, no struct, no `is_finished`, abort consumes the handle (Tokio: `&self`) — TK1 |
| timeout / timeout_at | plain form `-1` sentinel means elapsed *or* future returned -1 — TK4 (flag form above fixes it) |
| interval | first tick immediate; MissedTickBehavior Burst (default)/Delay/Skip; ms only |
| oneshot | i64 only; send returns code not value-in-Err; closed recv = -1 sentinel; multiple receivers not prevented |
| mpsc bounded | i64 only; bare cell, no Sender/Receiver split; reserve/try_reserve/send_reserved + sender count present; `receiver_clone`/count is a divergence (Tokio mpsc has one Receiver); recv -1 sentinel |
| mpsc unbounded | i64 only; growable ring, sender-count close; no WeakSender |
| watch | i64 only; seen-version user-held; no Sender/Receiver types, no `borrow_and_update` marking |
| broadcast | i64 only; cursor user-held; send returns receiver count, subscribe/drop counted, lagged recv = -2, closed recv = -1; no Receiver type |
| Notify | permit/FIFO notify_one/notify_waiters, register+cancel ticket (cancelled/dead tickets skipped via 20 ms heartbeat, fairness kept; TK9); poll-sleep (1 ms) waiting (TK2), no `Notified` future type |
| Mutex | i64 value only; explicit unlock + owned-guard cell with double-release protection (oracle-checked), no RAII guard (TK3); poison-free like Tokio (is_poisoned always 0, oracle-checked relock), abort-while-holding still leaks (TK9); fairness not guaranteed |
| RwLock | i64 only; explicit unlocks + read/write owned-guard cells, write-guard downgrade to read in place (oracle-checked); try/async upgrade is a documented extension (Tokio has no upgrade; sole-reader only, deadlock if other readers never release); fairness/writer-preference not guaranteed |
| Semaphore | acquire/acquire_many/try_acquire_many/add_permits/forget_permits/release/close + owned permit guard cells (oracle-checked); no permit RAII (TK3), fairness not guaranteed |
| OnceCell | i64 only; get_or_init takes value, not closure; no `get_mut`/take |
| metrics | counted spawn/block_on/abort only; uncounted spawn invisible; no per-worker metrics |
| net TcpListener/TcpStream | loopback bind/accept/connect, accept with peer addr filled into a caller addr4/addr6 cell (oracle-checked loopback + peer port), byte read/write, try_read would-block, readable/writable poll, shutdown_write, peer/local addr packed IPv4 (oracle-checked); no (stream, SocketAddr) tuple return (TK1), byte-at-a-time, connect blocking-then-nonblock, raw syscalls (TK7) |
| net TcpSocket + options | v4 socket_new/bind/connect + v6 socket6_new/bind_addr/bind_loopback/listen/connect_addr/connect_loopback, nodelay/keepalive/reuse_addr/reuse_port/linger/recv+send buffer sizes set+get, only_v6 set+get (oracle-checked echo + reuse; buffer sizes kernel-doubled so >= asserted); loopback-proven, options are fd-level on any socket cell, no SocketAddr type (TK15) |
| io split halves | tcp/unix/duplex/udp read/write half cells, wrong-direction -3, write-half shutdown EOF (oracle echo-checked; UDP halves are an extension — Tokio UdpSocket has no split, Arc sharing checked for echo values); direction-tagged cells not owned types, close does not refcount/close the fd (TK13) |
| time paused clock | explicit clock cell: pause/resume/advance/auto-advance, paused sleep/interval/timeout (oracle-checked vs test-util pause); plain tokio_sleep/interval/timeout stay real-time — no executor clock hook (TK13); auto-advance jumps to own deadline, not idle-detected |
| net UdpSocket | loopback bind/send_to/recv_from/connect/send/recv byte datagrams, try_recv would-block, peer recorded, readable/writable poll (oracle echo-checked); options broadcast/TTL/multicast ttl+loop+interface, join/leave multicast v4 on loopback interface, recv/send buffer + reuse addr/port fd-level, bind_any (oracle-checked options + join/leave; buffer/reuse have no Tokio UdpSocket surface — socket2 shape); buffer send/recv are try_ sync only (TK8), raw syscalls (TK7); split halves extension (above); multicast delivery scenario exact vs oracle, delivered-or-not value not exposed |
| io duplex + copy + buffer forms | bounded duplex pair, io::copy + copy_bidirectional, caller-buffer read_buf/try_read_buf/read_exact_buf/read_to_end_buf (capped)/write_buf/write_all_buf over tcp/fs/duplex/fd/unix/split (oracle-checked); byte-at-a-time under the buffer, counts packed into one songkhya, no AsyncRead/AsyncWrite/ReadBuf traits, read_to_end does not grow (TK13) |
| io BufReader/BufWriter | buffered byte read/write + flush over tcp/fs/duplex, read_line byte form into caller io_buf (incl. \n, count yielded) + Lines next_line stripping \n/\r\n, -1 at EOF (oracle-checked); no lekha/String line result (TK10), long lines yielded in buf-sized pieces, writer flushes when buffer fills (Tokio: on next write), byte-at-a-time |
| fs File + dir/metadata | create/open/read/write byte, size, seek, remove, create_dir/remove_dir + create_dir_all/remove_dir_all recursive (oracle-checked nested, symlink-safe), read_dir (count/name bytes/contains), metadata size/mode/permissions_mode/is_dir/is_file/is_symlink/uid/gid/mtime sec+nsec/nlink/ino, set_permissions + file set_permissions (chmod/fchmod), rename/copy/hard_link/symlink/read_link/symlink_metadata/try_exists/canonicalize into caller buffer, OpenOptions builder (read/write/append/truncate/create/create_new + unix mode/custom_flags ext, O_TRUNC effect oracle-checked), offset pread/pwrite byte+buffer, set_len, sync_all/sync_data (oracle-checked mode 0o600 create + 0o640 set + metadata ext bits; offset io is the std FileExt shape — Tokio fs itself has no read_at/write_at); byte-at-a-time, entry names not lekha values (TK10), canonicalize via /proc/self/fd readlink, read_dir single getdents call cap 256 entries, dir_all path cap 1000 bytes, no Permissions/Metadata/SystemTime value types (bare mode + sec/nsec scalars), raw syscalls (TK7) |
| io stdin/stdout/stderr | fd handles 0/1/2, byte read/write (oracle fd-checked); stdin set nonblocking (Tokio: blocking pool), no buffering/locking |
| net UnixListener/UnixStream | filesystem-path bind/accept/connect, byte io, try_read would-block, shutdown_write (oracle echo-checked); no abstract sockets, no peer creds, connect blocking-then-nonblock (TK7) |
| net lookup_host | getaddrinfo FFI, first IPv4 + count and IPv6 count/first-into-addr6-cell/new/async forms (oracle-checked ::1 literal + localhost v6 presence); blocking on executor (Tokio: blocking pool), results are packed cells not SocketAddr values (TK15), extern routes consumer builds through cc (TK11) |
| process Command/Child | fixed argv <= 4 borrowed lekha args, env pairs <= 4 borrowed "KEY=VALUE" literals + env_clear + env_remove + current_dir + uid/gid builders (oracle-checked env+cwd+env_remove output+own-id uid/gid spawn), piped stdin/stdout/stderr byte io, wait/try_wait/kill(SIGKILL)/kill_signal/id/kill_on_drop explicit (oracle-checked true/false/echo/cat/stderr/kill); env empty unless pairs added (env_remove records intent, no inherited env to remove from), env_clear order vs env() not tracked, no envs/stdin-stdout builders beyond piped flags, uid/gid failure exits 127, bad cwd exits 127, wait yields -signo for signal death, spawn failure exits 127 (TK11/TK12) |
| signal | unix signal streams + ctrl_c/terminate handles via signalfd, raise-to-self (oracle-checked SIGUSR1/SIGTERM); creating a stream blocks the signal process-wide and close unblocks (Tokio registry does not block), one signo per stream, no Windows ctrl events (TK11) |
| net IPv6 Tcp/Udp | ::1 loopback bind/accept/connect/echo + accept-with-addr + TcpSocket v6 + Udp6 send_to/recv_from/connect/send/recv, packed group addr cells, peer/local is_loopback + peer port (oracle-checked); no SocketAddr/Ipv6Addr type (TK15), byte-at-a-time, raw syscalls (TK7) |
| io AsyncFd | register raw fd + interest, readable/writable poll + async waits, try_io byte read/write, readiness bits, into_fd/close, pipe pair (oracle-checked vs real AsyncFd); level-triggered poll only — no edge registration, no clear_ready guard, try_io is a byte op not a user closure (TK14/TK6), registration mutates fd to nonblocking |
| sync owned guards | Mutex/RwLock/Semaphore owned-guard cells: lock_owned/read_owned/write_owned/acquire_owned(+many)/try_ variants, write-through set_value, explicit release with double-release protection (oracle-checked); NOT RAII — forgetting release or abort while holding leaks (TK3/TK9), guard is a bare cell not a typed guard |
| task values + waiting | scalar (i64) only everywhere (TK1); poll-sleep (1 ms), no parking/waker (TK2) |

## MISSING (6 areas, non-exhaustive)

- multi-thread scheduler, work stealing, `spawn_blocking`
  (inexpressible with user closure, TK6), `JoinSet`
  (cannot store tasks, TK1), `task_local!`, `coop` budget
- time: `Instant`/`Duration` types (start_paused
  builder wiring present for runtime forms, TK13)
- sync: `SetOnce` as distinct type, generic payloads,
  RAII `OwnedMutexGuard` etc. (cell shape only),
  WeakSender
- io: `AsyncRead`/`AsyncWrite` buffer traits,
  `ReadBuf` type, AsyncFd clear_ready/edge readiness,
  owned split-half types
- net: peer/local addr types (packed cells only,
  TK15); multicast datagram delivery proof
- runtime `Handle`, `EnterGuard`, blocking pool;
  macros `#[tokio::main]`/`select!`/`join!`/`pin!`;
  tracing / `tokio-util` / `tokio-stream` / test utilities

## Step 12 candidates

io AsyncFd clear_ready if TK14 moves; sync RAII
guards if TK3/TK9 move; fs read_dir lekha names if
TK10 moves; process envs/args owned strings if TK12
moves; time Instant/Duration types if TK13 moves;
JoinSet/spawn_blocking only if TK1/TK6 move upstream;
SocketAddr type if TK15 moves; otherwise macros
shape (select!/join! cell forms), task-local cell,
coop budget cell, fs watch/inotify shape, TcpStream
peek/ready forms, bench repeat-median harness.
