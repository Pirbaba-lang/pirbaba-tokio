# Bench — pirbaba-tokio vs real Tokio (Step 9)

Same workloads both sides, checksums asserted equal in
CI (`scripts/bench_compare.sh`): pirbaba bench is
`examples/bench/main.prr` on released Pirbaba 0.13.1,
oracle bench is `tools/oracle` in `bench` mode on real
Tokio 1.55.0, both current-thread, same CI runner.

Honest limits, before any number:

- Pirbaba timing is millisecond resolution (TK5); a
  0–2 ms Tokio time makes the ratio meaningless, and
  the script prints `n/a (tokio <1ms)` at 0 ms.
- CI runners are noisy and shared; one run is a
  measurement, not a perf claim. No ratio here is a
  gate and none is claimed as "faster/slower than
  Tokio" in general.
- The shapes differ by design: Pirbaba sync waits are
  poll-sleep (1 ms, TK2) where Tokio parks on wakers,
  and Pirbaba io is byte-at-a-time under the buffer
  forms (TK7/TK13). The bench measures that design,
  not just codegen.

Workloads:

| bench | workload |
|---|---|
| spawn_yield | 2,000 spawned tasks, each yields once then mpsc-sends its index; receiver sums |
| yield_loop | one task, 20,000 yield_now |
| mpsc_throughput | 20,000 messages through a bounded mpsc (cap 64), producer task + consumer sum |
| tcp_echo_byte | 300 loopback TCP round trips, 1 byte each way (byte io) |
| tcp_echo_buf | 100 loopback TCP round trips, 64 bytes each way (buffer io; byte-at-a-time underneath) |
| timer_sleep1 | 50 sequential sleep(1 ms) |

## Measured (CI)

Numbers are filled in from the Step 9 CI bench job
log after it runs; until then this section is
intentionally empty rather than estimated.
