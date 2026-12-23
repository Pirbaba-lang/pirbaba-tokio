# Changelog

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
