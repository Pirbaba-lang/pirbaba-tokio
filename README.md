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

**Status: Step 1 core (package 0.1.0, requires Pirbaba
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
+ counted in-binary cases, and diffs 23 scenario lines
against a real-Tokio `=1.55.0` oracle
(`tools/oracle`, CI only, not shipped). One divergence is
asserted explicitly: `builder_workers_actual` is 1 here,
4 in real Tokio.

## Licence

MIT; see [LICENSE](LICENSE) and [NOTICE](NOTICE).
Upstream reference: tokio 1.55.0 @ 5fb19a83,
Copyright (c) Tokio Contributors.
