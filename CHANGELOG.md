# Changelog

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
