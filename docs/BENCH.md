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

Step 9 run: CI 51282155278 on b11e26b, Pirbaba
0.13.1 vs Tokio 1.55.0, checksums exact on all 6
workloads.

| bench | ops | pirbaba ms | tokio ms | ratio pirbaba/tokio |
|---|---:|---:|---:|---:|
| spawn_yield | 2000 | 96 | 1 | 96.00x |
| yield_loop | 20000 | 16 | 11 | 1.45x |
| mpsc_throughput | 20000 | 430 | 1 | 430.00x |
| tcp_echo_byte | 300 | 325 | 4 | 81.25x |
| tcp_echo_buf | 6400 | 8110 | 1 | 8110.00x |
| timer_sleep1 | 50 | 53 | 103 | 0.51x |

Reading, honestly: yield_loop is near Tokio (1.45x);
timer_sleep1 is Tokio's ~2 ms sleep granularity vs
Pirbaba's ~1 ms, not a speed win. Everything that
waits is poll-sleep bound (TK2): mpsc and TCP echo
pay ~1 ms per wait cycle where Tokio parks, and
tcp_echo_buf is the worst case — the buffer layer is
byte-at-a-time (TK7/TK13), so 6,400 bytes pay
thousands of 1 ms poll cycles (8.1 s). These ratios
measure the current design's waiting shape, not a
general perf claim; a waker API (TK2) and a real
buffer io path are the fixes that would move them.

## Step 10 after (perf slice, same workloads)

Step 10 run: CI 51283480743 on d732c01 (0.10.0),
checksums exact 6/6. Changes: bulk buffer io (one
read/recv or write/send syscall per chunk into/out of
the caller io_buf for tcp/fs/fd/unix/split; duplex ring
drain/fill in one sync pass), adaptive wait tick at 50
wait sites (bounded yields + sleep(0) spins inside a
1 ms wall budget, then 1 ms poll-sleep — bounded so
the Step 1 yield-starvation hang cannot recur),
chunked copy/copy_bidirectional (8 KiB), BufReader
fill / BufWriter flush bulk.

| bench | ops | Step 9 pirbaba ms | Step 10 pirbaba ms | Step 10 tokio ms | Step 10 ratio |
|---|---:|---:|---:|---:|---:|
| spawn_yield | 2000 | 96 | 199 | 1 | 199.00x |
| yield_loop | 20000 | 16 | 12 | 10 | 1.20x |
| mpsc_throughput | 20000 | 430 | 133 | 1 | 133.00x |
| tcp_echo_byte | 300 | 325 | 11 | 5 | 2.20x |
| tcp_echo_buf | 6400 | 8110 | 4 | 1 | 4.00x |
| timer_sleep1 | 50 | 53 | 54 | 103 | 0.52x |

Reading, honestly: bulk io removed the byte-at-a-time
cliff (tcp_echo_buf 8110 -> 4 ms, tcp_echo_byte
325 -> 11 ms) and the wait tick cut mpsc 430 -> 133 ms.
spawn_yield got worse this run (96 -> 199 ms): the
wait-tick spin costs when 2,000 senders contend, and
the 1 ms Tokio denominator makes the ratio itself
meaningless (TK5) — the absolute ms is the number to
watch, and it regressed. Remaining gap is still the
waiting shape (TK2: no waker/parking API), not io.
One CI run each side; runner noise applies.
