# Pirbaba problems faced building pirbaba-tokio

Protocol: minimal repro, expected vs actual, version,
severity, workaround. Forwarded to the Pirbaba creator
chat (queued; must not derail its current priority);
this repo never patches the compiler. All on released
Pirbaba **0.13.1**.

Repro status, honestly: TK1-TK3 and TK5 are confirmed
against `LANGUAGE.md` §8a of the compiler repo and by
the design they forced in `src/lib.prr`; the repro
snippets below are the Tokio-shaped code that cannot be
expressed, not programs run in this repo's CI (CI-only
law, and a repro that must fail to compile does not
belong in the shipped build). The creator chat can
compile each snippet directly. TK4 is confirmed by
§8a's documented sentinel and by this repo's cases.

Inherited context (already reported elsewhere, not
re-filed): CL36 impl-method cap (lean std imports),
CL45 `boraddo` contents unspecified (explicit zeroing).

## Step 1

### TK1 — Future/Task cannot be struct fields/payloads; no JoinHandle<T>, no generic spawn, scalar payloads only

Severity: high (shapes the whole API).

Tokio's core handle is `JoinHandle<T>`: a struct wrapping
the task, with `abort(&self)`, `is_finished()`, and
`await` yielding `Result<T, JoinError>`. In Pirbaba
0.13.1, `Future<T>`/`Task<T>` cannot be struct fields,
payloads, array elements, generic arguments or
references (§8a), async fns are not generic, and `T`
must be scalar. Minimal repro of the wanted shape:

```pirbaba
kathamo JoinHandle { gopon task: KajDol<songkhya> }
ekshathe kaj spawn_generic<T>(fut: Bhabishyat<T>) -> T {
  ferot opekkha fut;
}
```

Expected (Tokio shape): both expressible.
Actual: neither is; the bare `KajDol<songkhya>` must be
the handle, `tokio_abort` consumes it (Tokio abort takes
`&self`, so abort-then-await-the-JoinError is
inexpressible), and every channel/mutex value is
`songkhya` only.
Workaround: facade functions over bare `KajDol` and bare
cell addresses; documented in docs/PARITY.md.
Ask: allow Future/Task as struct fields (at least
private, move-only), or bless a JoinHandle-shaped
builtin; generic async fn / non-scalar T would unlock
typed channels.

### TK2 — No user-visible poll/waker API; sync waiting must poll-sleep (1 ms)

Severity: high (semantics + cost).

Tokio sync primitives park the task and wake it via
`Waker`. Pirbaba §8a: "no user-visible poll/waker API".
Minimal repro of the wanted shape:

```pirbaba
ekshathe kaj wait_cell(cell: songkhya) -> songkhya {
  // wanted: register current waker on cell, return Pending;
  // sender wakes exactly this task.
  ferot opekkha park_on(cell);
}
```

Expected: a park/wake primitive (or poll fn with waker).
Actual: only yield/sleep/select/task-completion wake a
task, so oneshot/mpsc/Notify/Mutex/Semaphore waits are
`jotokkhon ... { opekkha ghumo(1); }` poll-sleep loops.
(A yield loop was tried first: Step 1 CI run 51269688840
hung in run_tests and was cancelled — a yielding waiter
can starve the task it waits on; 1 ms sleep waits let
the executor advance. Scheduling fairness of yield is
part of this ask.)
Observable results match the oracle; wakeup cost and
fairness do not, and a busy cell spins the executor.
Workaround: poll-sleep (1 ms) cells (FIFO ticket for Notify).
Ask: expose waker registration (e.g. `park(cell)` /
`wake(cell)` builtins) or a user poll API.

### TK3 — Async fn return is scalar-only; no RAII Mutex guard

Severity: medium.

Tokio `Mutex::lock().await` returns `MutexGuard<'_, T>`
whose drop unlocks. Async fns return scalars only, so:

```pirbaba
kathamo MutexGuard { gopon cell: songkhya }
ekshathe kaj lock(cell: songkhya) -> MutexGuard {
  ferot MutexGuard { cell: cell };
}
```

Expected: guard struct returnable from async fn, drop
unlocks. Actual: inexpressible; `tokio_mutex_lock`
yields the i64 value and unlock is an explicit
`tokio_mutex_unlock(cell, new_value)` call — forgetting
it deadlocks the cell, and cancellation while holding
the lock never unlocks.
Workaround: explicit unlock, documented.
Ask: non-scalar async return (at least handle structs),
ideally with drop-on-cancel.

### TK4 — Cancelled/timeout/closed all collapse to the -1 sentinel

Severity: medium.

§8a: await/block_on on a cancelled task yields `-1`.
The same sentinel is the only encoding available for
timeout-elapsed, oneshot-closed, mpsc-closed-drained in
this facade, because there is no `Result<T, E>` async
return (TK3). Minimal repro:

```pirbaba
ekshathe kaj neg() -> songkhya { ferot 0 - 1; }
kaj mul() -> songkhya {
  // both print -1; indistinguishable
  ferot chaliye_dao(bachai2(neg(), ghumo(50)));
}
```

Expected: distinguishable outcomes (Tokio:
`Result<T, Elapsed>` / `JoinError::is_cancelled`).
Actual: `-1` for elapsed, cancelled, closed, and a
genuine -1 value. Cases in this repo assert the
sentinel and document the ambiguity; state-query
functions (`tokio_oneshot_state`, `tokio_mpsc_is_closed`)
partially disambiguate channels, not timeout/cancel.
Ask: a status query for tasks (is_cancelled/is_finished)
or Result-shaped async return.

### TK5 — No std monotonic clock; Instant::now needs a raw syscall

Severity: low-medium.

Tokio `time::Instant::now()` is core API. Pirbaba
0.13.1 std has no public clock function (searched
`std/*.prr`: only TLS-internal `tls_core_now_ms` and
file mtimes). Minimal repro: there is no std call to
write; the facade uses

```pirbaba
onirapod { dhoro r: songkhya = syscall(228, 1, buf, 0); }
```

(clock_gettime CLOCK_MONOTONIC, Linux x86-64 number
228 — non-portable, unsafe, leaks a 16-byte buffer per
call.) Expected: `std` monotonic `now_ms()` (and
ideally wall clock) in all three spellings.
Workaround: raw syscall in `tokio_instant_now_ms`.
Ask: add std clock; every timeout/deadline user needs it.

## Step 2

### TK6 — spawn_blocking with a user closure is inexpressible; thread workers reject fn values

Severity: medium (blocks a whole Tokio API area).

Tokio `task::spawn_blocking(|| ...)` runs a user closure
on a blocking thread pool. Pirbaba thread workers reject
closures/fn values (LANGUAGE.md thread section), so a
library cannot accept the user's work as a value:

```pirbaba
kaj tokio_spawn_blocking(f: kaj(songkhya) -> songkhya, arg: songkhya) -> songkhya {
  ferot suta_chalu(f, arg);
}
```

Expected: fn value accepted as thread worker (with
Send-style checks), result joinable/awaitable.
Actual: worker must be a named fn at the call site, so
only the end user can spawn their own named worker —
no library-level spawn_blocking, and no JoinSet either
(tasks cannot be stored, TK1), so neither is faked in
Step 2. Same root limits OnceCell::get_or_init to a
value argument instead of an init closure.
Workaround: none at library level; documented in
docs/PARITY.md MISSING.
Ask: fn-value/closure thread workers with capture checks,
or a blocking-pool builtin taking a fn value.

## Step 3

### TK7 — std net/fs are blocking-only with private fds; no nonblock/readiness surface, no async buffer type

Severity: medium (forces raw syscalls for any async io).

Tokio `net::TcpListener/TcpStream` and `fs::File` are
readiness-driven. Pirbaba 0.13.1 std `net.prr` says
"Blocking sockets only", `TcpListener`/`TcpStream` fds
are `priv`, and there is no `set_nonblocking`, `poll`,
or readiness call in std (searched `std/net.prr`,
`std/io.prr`, `std/fs.prr`); `fs.prr`/`file.prr` are
whole-file blocking helpers. A library therefore cannot
build async io on std handles:

```pirbaba
byabohar net;
dhoro bodlano l: tcp_shrota = tcp_shrota_notun();
// no way to get l's fd, set O_NONBLOCK, or poll it;
// tcp_grohon(l, ...) blocks the whole executor.
```

Expected: std nonblocking mode + poll/readiness (or
async net/fs in std), fd access for library layers.
Actual: Step 3 implements own fds via raw Linux x86-64
syscalls (socket/bind/listen/accept4/connect/poll/
recv/send, open/read/write/lseek/fstat), poll-sleep
readiness (TK2), byte-at-a-time io because async
payloads are scalar-only and there is no buffer type an
async fn can fill (TK1-adjacent), and `connect` is
blocking-then-nonblock — a dead remote would stall the
executor. Non-portable and unsafe, like TK5.
Workaround: raw-syscall fd layer in `src/lib.prr`
Step 3 section; loopback echo + fs roundtrip are
oracle-checked in CI.
Ask: std `set_nonblocking` + `poll` readiness (all
three spellings), or async TcpListener/TcpStream/File
in std; a byte-buffer type usable across await points.

### TK8 — async fn with no await is rejected

Severity: low.

Tokio/Rust `async fn` with no `.await` is legal (an
immediately-ready future). Pirbaba 0.13.1 rejects it
with the generic closure/async error, no hint that the
missing await is the cause. Minimal repro:

```pirbaba
ekshathe kaj send_now(cell: songkhya, v: songkhya) -> songkhya {
  ferot tokio_mpsc_unbounded_try_send(cell, v);
}
```

Expected: compiles; or a diagnostic naming the cause.
Actual: `closure/async error: bad capture, await
outside async fn, or unsupported closure/async form`
(Step 3 first CI run 51272044238, four such fns:
unbounded send, tcp connect, fs read/write byte).
Workaround: `dhoro z: songkhya = opekkha chharo();`
(yield) at the top of each — observable only as an
extra cooperative yield.
Ask: accept await-free async fns, or name the cause in
the diagnostic.

Update (same Step 3): yield-await in the four fns did
NOT clear the error (CI run 51272213275, identical
location) — await-free async is not the (only) cause.
The lib had grown to 69 async fns in one module
(Step 2: 39); suspect an async-fn count/form limit
around 64 per module, undocumented, with the generic
diagnostic and a spliced-source location
(`lib.prr:37:14229`) that does not name the fn.
Workaround applied together: Step 3 Bangla async
aliases omitted (69 -> 61 async fns in the module;
Banglish async aliases kept), `onirapod` blocks moved
out of async fns into sync helpers, `byte` param
renamed. Ask: document the limit, name the offending
fn in the diagnostic, raise/remove the cap so 1:1:1
async aliases fit.

Update 2: 61 async fns + no onirapod in async still
failed identically (CI run 51272960410). Remaining
novel form in Step 3: the only async fns with more
than 3 params were tokio_tcp_connect / tokio_tcp_jog
(5 params; LANGUAGE.md says async <= 6 scalar params).
Suspect the real async param cap is lower (fn-value
cap is 3). Workaround: async core takes packed IPv4
+ port (2 params), 5-arg form is a sync wrapper
returning the future. Creator ask: state the true
async param cap in LANGUAGE.md / diagnostic.

Update 3 (confirmed): packed-IP connect cleared the
lib (demo+consumer built, CI run 51273216362), and
the same error then fired on the cases' only 4-param
async fn. Root cause: async fn param cap is 3 in
released 0.13.1, despite LANGUAGE.md stating <= 6.
Minimal repro: any `ekshathe kaj f(a,b,c,d)` — generic
closure/async diagnostic, spliced-source location.
Workaround: async cores take <= 3 params (pack args),
wider forms are sync wrappers returning the future.
Bangla async aliases restored (67 async fns in the
module build fine — no count cap at that size).

### TK9 — async cancellation cleanup undocumented (drop of async locals on abort)

Severity: medium.

Tokio cancel semantics need a wait registration to
deregister when its future is dropped/aborted (Notify
queue place, Barrier arrival). Pirbaba 0.13.1
LANGUAGE.md §8a says a cancelled task "is never polled
again" and its remaining body never runs, but says
nothing about whether droppable struct locals held
across an await in the cancelled async fn are dropped.
Without that guarantee a library cannot implement
cancel-safe registration waits. Minimal repro shape
(Step 4, `src/lib.prr` TkWaitGuard + scenario
`cancel_notify` in `tests/cases/main.prr`):

```pirbaba
kathamo Guard { cell: songkhya, ticket: songkhya }
bastobayon FeleDao jonno Guard {
  kaj fele_dao(&bodlano ami) -> songkhya {
    dhoro r: songkhya = deregister(ami.cell, ami.ticket);
    ferot 0;
  }
}
ekshathe kaj notified(cell: songkhya) -> songkhya {
  dhoro ticket: songkhya = register(cell);
  dhoro bodlano guard: Guard = Guard { cell: cell, ticket: ticket };
  dhoro r: songkhya = opekkha wait_ticket(cell, ticket);
  guard.ticket = -1;
  ferot r;
}
// spawn two notified() waiters, abort the first,
// notify_one: does the second wake (guard drop ran),
// or is the wakeup lost on the dead ticket?
```

Expected: documented guarantee either way — drops of
async locals run on cancel/select-loser abandonment
(like Rust future drop), or an explicit cancellation
hook. Actual: undocumented in 0.13.1, and CI run
51275296928 proved the drop does NOT run on abort:
`cancel_notify` timed out (-1, want 20) and the
waiter count leaked at 2 (PASS 168/170, everything
else green). Workaround shipped: explicit
`tokio_notify_cancel` / `tokio_barrier_cancel`
register+cancel APIs, plus a Notify waiter heartbeat —
`notify_one` deregisters head tickets whose heartbeat
is stale > 20 ms (dead waiter) so the wakeup reaches
the next live waiter; a live waiter stalled > 20 ms
could be falsely deregistered, which is the named
divergence. Barrier abort still needs explicit cancel.
Ask: document (and guarantee) drop-on-cancel for
async locals, or provide a cancellation cleanup hook.

### TK10 — no lean byte-buffer to lekha construction (dir entry names)

Severity: low.

`fs::read_dir` entry names and datagram/buffer payloads
arrive as raw bytes. Building a `lekha`/`nijlekha`
value from a byte buffer requires importing std string
(`bait_jog` push-by-byte on `nijlekha`), which a lean
library cannot do without spending the CL36 method
budget on the whole string module; there is no small
`lekha_from_bytes(ptr, len)`-style constructor in the
always-available surface. Minimal repro shape:

```pirbaba
byabohar alloc; // lean imports only (CL36)
// getdents64 gives name bytes at buf+19, length n;
// no way to hand the caller a lekha name value.
```

Expected: a byte-buffer to string constructor usable
with lean imports (all three spellings), or dir-entry
names in std fs without importing all of fs/string.
Actual: Step 4 exposes entry names as byte access
(`tokio_fs_dir_entry_name_byte` / `_len` / `_type`)
plus `tokio_fs_dir_contains(cell, "a.txt")`, and
buffer io as raw buffer addresses.
Workaround: byte access + contains, as above.
Ask: lean `lekha`/`nijlekha` from-bytes constructor.

## Step 5

### TK11 — no std process/signal/unix-socket/DNS surface; DNS FFI changes consumer linkage

Severity: medium.

Tokio Step 5 areas have no Pirbaba std counterpart in
0.13.1 (extends TK5/TK7): no process spawn/wait, no
signal streams, no unix sockets, no DNS resolution.
Workarounds shipped, all raw Linux syscalls except DNS:
fork/execve/wait4/pipe2 for `process::Command`,
signalfd + rt_sigprocmask for signal streams (creating
a stream blocks the signal process-wide — Tokio's
registry does not block, a real semantic divergence),
AF_UNIX socket syscalls, and `extern "C" getaddrinfo`
for `lookup_host`. The DNS part has a second edge:
per LANGUAGE.md §8d, an `extern "C"` declaration routes
the build through `cc`, so every consumer of this
library inherits cc/dynamic linkage even if it never
calls lookup_host — there is no optional/lazy FFI
surface a library can hide behind. Minimal repro shape:

```pirbaba
byabohar alloc;
byabohar tokio; // consumer only spawns tasks
kaj mul() -> songkhya {
  ferot tokio_block_on(tokio_ready(42));
}
// Still cc-routed/dynamic because lib.prr declares
// extern "C" getaddrinfo for lookup_host.
```

Expected: std process/signal/unix/DNS modules (all
three spellings) with nonblocking fds, or at minimum
an FFI form whose linkage cost is paid only by
consumers that use it. Actual: raw syscalls + signalfd
blocking divergence + library-wide cc routing.
Ask: std modules for these areas; failing that,
document the consumer-linkage consequence of a library
extern in §8d and consider dead-extern elimination.

### TK12 — no owned-string storage in handle cells; Command argv is borrowed literals

Severity: low.

`process::Command` must own its program/argv strings
between builder calls and spawn. A lean library cell
can only store borrowed `lekha` pointers
(`lekha_thikana(arg)`); owning a copy needs std string
(`nijlekha`) with its CL36 method-budget cost, the
same wall as TK10. Minimal repro shape:

```pirbaba
byabohar alloc; // lean imports only (CL36)
kaj build() -> songkhya {
  dhoro cmd: songkhya = tokio_command_new("/bin/echo");
  dhoro a: songkhya = tokio_command_arg(cmd, "hi");
  ferot cmd; // cell holds borrowed pointers only;
  // a runtime-built arg would dangle after return
}
```

Expected: a lean owned-string type / cell storage
usable without importing all of std string, or
Command-shaped std process API owning its argv.
Actual: Step 5 caps argv at 4 borrowed args and
documents literals-only; env/cwd builders trimmed for
the same reason. Ask: lean owned-string constructor +
storage (with TK10's from-bytes constructor).

### TK13 — no executor clock hook / trait-object io; paused clock and split halves are cell-shaped divergences

Severity: medium.

Step 6 copied three Tokio areas that need runtime or
type-system hooks Pirbaba 0.13.1 does not expose:

1. `time::pause`/`advance`: Tokio pauses the runtime
   clock so every `sleep`/`interval`/`timeout` observes
   virtual time, and auto-advance fires when the runtime
   is idle. Pirbaba's executor `ghumo` sleep has no
   clock hook and there is no idle notification, so
   pirbaba-tokio ships an explicit clock cell taken only
   by `tokio_time_paused_sleep/interval/timeout` forms;
   plain `tokio_sleep` stays real-time while a clock
   cell is paused, and auto-advance jumps to the
   sleeper's own deadline instead of idle detection.
2. `io::split` / `TcpStream::into_split`: owned
   read/write half types that refcount the fd. With
   scalar-only async params and no droppable-owned
   handle in a cell (TK1/TK9/TK12), halves are
   direction-tagged cells; closing a half cannot close
   the fd when both halves drop.
3. `AsyncRead`/`AsyncWrite`/`ReadBuf`: buffer forms
   take kind+cell+caller-buffer cells (3 params, TK8);
   `read_to_end` cannot grow a byte Vec leanly, so it
   is capped at the caller buffer capacity.

Minimal repro shape:

```pirbaba
byabohar alloc;
byabohar tokio;
ekshathe kaj sleeper() -> songkhya {
  // No way for a library pause() to make this
  // executor sleep observe virtual time:
  ferot opekkha tokio_sleep(100);
}
kaj mul() -> songkhya {
  dhoro clock: songkhya = tokio_time_paused_new();
  dhoro adv: songkhya = tokio_time_advance(clock, 100);
  // sleeper() above still waits 100 real ms.
  ferot tokio_block_on(sleeper());
}
```

Expected: an executor clock hook (pause/advance/
auto-advance-on-idle) a runtime facade can drive, or
std time with paused-clock support; owned split-half /
trait-object io shapes. Actual: explicit clock cell +
paused-only forms, direction-tagged split cells,
capped read_to_end — all documented in PARITY.md.
Ask: executor clock injection + idle callback;
failing that, document that library-level paused time
is inexpressible over `ghumo`.

### TK14 — no edge-triggered readiness registration; AsyncFd is level-triggered poll, no clear_ready

Severity: medium.

Step 7 copied `io::unix::AsyncFd`: register a raw fd
with an interest, await readable/writable, then
`try_io` with a closure; the readiness guard's
`clear_ready` re-arms edge-triggered notification so
a partial drain does not spin. Pirbaba 0.13.1 exposes
no readiness registration at all — no epoll/kqueue
hook, no waker (TK2), no user closure for try_io
(TK6) — so pirbaba-tokio polls the fd (1 ms
poll-sleep): readiness is level-triggered,
`readiness()` reports current bits, there is no
clear_ready, and a waiter that does not drain the fd
will observe readiness again immediately (Tokio
would not re-notify until clear_ready + new edge).
Registration also has to mutate the fd to
nonblocking itself; nothing enforces that other
holders of the fd agree.

Minimal repro shape:

```pirbaba
byabohar alloc;
byabohar tokio;
kaj mul() -> songkhya {
  dhoro pipe: songkhya = tokio_io_pipe_new();
  dhoro afd: songkhya = tokio_asyncfd_new(
    tokio_io_pipe_read_fd(pipe), TOKIO_INTEREST_READABLE);
  // No clear_ready / edge re-arm exists to call after
  // a partial drain; readiness stays level-triggered:
  ferot tokio_asyncfd_readiness(afd);
}
```

Expected: a std readiness registry (epoll-backed
register/readable/writable with edge semantics and
clear_ready) a runtime facade can drive, or a
documented poll-based AsyncFd in std. Actual:
library-level poll-sleep, level-triggered, try_io
reduced to a byte operation. Ask: std AsyncFd /
readiness registration with clear_ready; failing
that, document that edge-triggered readiness is
inexpressible over the current executor.

### TK15 — no lean SocketAddr/Ipv6Addr type; IPv6 is packed group cells, DNS stays IPv4-only

Severity: medium.

Step 7 added IPv6 loopback Tcp/Udp. There is no
lean std socket-address type to hand around: an
IPv6 address is four 32-bit groups + port in a word
cell (`tokio_addr6_new(g0,g1,g2,g3,port)`), peer
address reporting is reduced to is_loopback + port,
and `lookup_host` (getaddrinfo FFI, TK11) still
returns only the first IPv4 address — an IPv6 result
cannot be represented in the scalar return shape.
TcpSocket is IPv4-only for the same reason (its
bind/connect take packed IPv4 / port).

Minimal repro shape:

```pirbaba
byabohar alloc;
byabohar tokio;
kaj mul() -> songkhya {
  // ::1 as four groups + port; no addr value type,
  // and tokio_lookup_host("localhost", 80) can only
  // ever yield the IPv4 form:
  dhoro addr: songkhya = tokio_addr6_loopback_new(80);
  ferot tokio_addr6_is_loopback(addr);
}
```

Expected: a lean std `SocketAddr`/`Ipv6Addr` value
(128-bit address + port + family) usable in async
signatures within the TK8 param cap, and a
lookup_host form returning it. Actual: packed group
cells, is_loopback/port peer reporting, IPv4-only
DNS. Ask: std socket-address type + IPv6-capable
lookup; failing that, document the packed-cell
convention as the supported shape.

## Step 8 note — no new problem (TK16 not filed)

Step 8 (0.8.0) faced no new compiler/std problem
beyond extensions of already-filed ones, so no TK16
was filed; a no-new-problem note was sent to the
creator chat instead. Extensions hit, honestly:

- TK15 partially addressed: `lookup_host` now returns
  IPv6 results and TcpSocket v6 exists, but both in
  packed-cell shape — the missing `SocketAddr`/
  `Ipv6Addr` value type is still the wall.
- TK13 partially addressed: `start_paused` builder
  wiring exists for the runtime sleep/timeout/interval
  forms over an owned/injected paused clock cell, but
  plain `tokio_sleep` still cannot see the runtime
  clock — the executor clock hook is still missing.
- TK1: accept-with-addr fills a caller addr cell
  because the `(TcpStream, SocketAddr)` tuple return
  is inexpressible; Runtime/Builder handle structs
  cannot be async-fn params, so runtime sleep/timeout
  are sync wrappers returning futures.
- TK10: `read_line`/`Lines` are byte-form into a
  caller io_buf; no lekha/String line result.
- TK11: IPv6 lookup reuses the getaddrinfo FFI (same
  linkage cost); fs permissions/metadata ext are raw
  chmod/stat syscalls with bare mode + sec/nsec
  scalars (no Permissions/Metadata/SystemTime types).

## Step 9 note — no new problem (TK16 not filed)

Step 9 (0.9.0) faced no new compiler/std problem
beyond extensions of already-filed ones, so no TK16
was filed; a no-new-problem note was sent to the
creator chat instead. Extensions hit, honestly:

- TK7: UDP options/multicast, dir_all recursion and
  uid/gid are more raw syscalls (setsockopt ip_mreq,
  mkdir/rmdir/unlink/getdents, setgid/setuid in the
  forked child) because std has no lean socket/fs/
  process surface for them.
- TK12: env_remove can only delete a stored pair and
  record the key — there is no inherited environment
  (owned strings / environ access still missing), so
  Tokio's remove-from-inherited semantics cannot be
  expressed; uid/gid failure surfaces as exit 127,
  not a spawn error value (TK11 shape).
- TK10: create_dir_all/remove_dir_all walk borrowed
  path bytes into own buffers (1000-byte cap); no
  owned lekha path joining exists.
- TK5: bench timing is millisecond-resolution
  (clock_gettime ms), so sub-ms Tokio workloads make
  ratios n/a — a std monotonic clock with ns
  resolution would make the bench honest at small
  scales.
- TK2: stress/bench numbers measure poll-sleep
  waiting where Tokio parks; no waker API yet.

## Step 10 note (2026-12-23) — no new problem

Perf slice only; TK16 not filed. TK2 mitigation:
adaptive wait tick (bounded yields + sleep(0) inside
1 ms, then poll-sleep) at 50 wait sites — mpsc bench
430 -> 133 ms, but spawn_yield regressed 96 -> 199 ms
this run (spin cost under 2,000-sender contention);
a real waker/parking API (TK2) remains the fix.
TK7/TK13 mitigation: bulk buffer io, one syscall per
chunk — tcp_echo_buf 8110 -> 4 ms. Bench before/after
in docs/BENCH.md (CI 51283480743).

## Step 11 note (2026-12-23) — no new problem

Wait-tick tuning + bench widening + UDP split halves;
TK16 not filed. TK2 mitigation tuned: spin cut from
36 ticks/1 ms wall budget (clock alloc per tick) to
2 yields + 2 sleep(0) then poll-sleep — spawn_yield
199 -> 102 ms, mpsc 133 -> 71 ms (CI 51299998996,
docs/BENCH.md); contended mutex/semaphore rows now
measured (108 ms / 55 ms) and remain poll-sleep
bound. A waker/parking API (TK2) and ns clock (TK5)
remain the asks. UDP split halves are a documented
extension (Tokio 1.55 UdpSocket has no split; Arc
sharing oracle-checked for echo values); multicast
delivery scenario agreed exactly with the oracle on
the CI runner (compare script does not expose the
value, so delivery itself is not claimed here).

## TK16 — no task identity/context in the executor
(found Step 12, 2026-12-23, pirbaba-tokio)

Tokio `task_local!` is per-task storage: a value set
in `scope` is visible across awaits in that task,
invisible to other tasks, and access outside a scope
panics. Pirbaba 0.13.1's executor exposes no task id,
no current-task handle, and no per-task context slot,
so a task-local can only be a shared cell: every task
sees the same value, and a spawned child inherits
whatever the parent last set. Minimal shape of the
gap:

```pirbaba
// want: per-task; got: one shared cell for all tasks
dhoro tl: songkhya = tokio_task_local_new();
dhoro b: songkhya = tokio_task_local_scope_begin(tl, 7);
// a spawned task reading tl here sees 7 — in Tokio
// task_local! it would see its own (unset) value.
```

Ask: a task-context API in the executor — e.g.
`task_id() -> i64` plus a per-task i64 slot
(`task_context_get/set`), or scoped context
inheritance rules on spawn. Until then pirbaba-tokio's
task_local is a documented shared-cell divergence.
Same root also blocks coop budget being per-task
(Tokio's budget is per-task; ours is a shared cell)
and any `tokio::task::id()` equivalent.

## Step 12 note (2026-12-23)

Macros shape (select!/join! cell forms + biased
select over bachai2/3/4 — earliest arm wins ties,
matching `select! biased;`; Tokio's default random
order is inexpressible, TK2), task_local cell (TK16
above), coop budget cell (Tokio coop is unstable
upstream; oracle mirrors the arithmetic), TcpStream
peek (MSG_PEEK) + ready(interest) mask forms, fs
inotify watch shape (extension — Tokio has no fs
watch; oracle is raw libc inotify), bench harness
now median-of-3 runs per side. No other new problem
faced; TK17 not filed.
