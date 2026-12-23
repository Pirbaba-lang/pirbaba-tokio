#!/bin/sh
# Bench compare (Step 9, repeat-median Step 12):
# pirbaba-tokio bench vs real Tokio oracle bench mode,
# same workloads, each side run 3 times; reported ms
# is the median of the 3 runs. Checksums MUST match
# exactly on every run (same work done); elapsed
# times are reported with honest ratios and no gate —
# CI runners are noisy and Pirbaba timing is
# ms-resolution (TK5), so a ratio is a measurement of
# this run, not a perf claim. See docs/BENCH.md.
# Usage: ORACLE=tools/oracle/target/release/tokio-oracle \
#        BENCH=examples/bench/bench sh scripts/bench_compare.sh
set -eu
cd "$(dirname "$0")/.."
ORACLE="${ORACLE:-tools/oracle/target/release/tokio-oracle}"
BENCH="${BENCH:-examples/bench/bench}"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

for i in 1 2 3; do
  timeout 120 "$BENCH" > "$TMP/pirbaba.$i"
  timeout 120 "$ORACLE" bench > "$TMP/oracle.$i"
  grep '^BENCH ' "$TMP/pirbaba.$i" > "$TMP/pirbaba.$i.lines"
  grep '^BENCH ' "$TMP/oracle.$i" > "$TMP/oracle.$i.lines"
done
echo "pirbaba bench lines: $(wc -l < "$TMP/pirbaba.1.lines") (x3 runs)"
echo "oracle bench lines:  $(wc -l < "$TMP/oracle.1.lines") (x3 runs)"

# Checksum + ops equality per bench, every run, in order.
for i in 1 2 3; do
  awk '{print $2, $3, $5}' "$TMP/pirbaba.$i.lines" > "$TMP/pirbaba.$i.sums"
  awk '{print $2, $3, $5}' "$TMP/oracle.$i.lines" > "$TMP/oracle.$i.sums"
  if ! diff -u "$TMP/oracle.$i.sums" "$TMP/pirbaba.$i.sums"; then
    echo "FAIL bench_compare: checksum/ops mismatch in run $i above"
    exit 1
  fi
done
echo "ok bench checksums exact (same work both sides, 3/3 runs)"

# Median ms per bench (middle of the 3 runs).
median_lines() {
  # $1 = file prefix (pirbaba|oracle); prints
  # "name ops median_ms checksum" per bench, in order.
  awk '
    { ms[$2] = ms[$2] " " $4; ops[$2] = $3; sum[$2] = $5;
      if (!seen[$2]) { seen[$2] = 1; order[++n] = $2 } }
    END {
      for (k = 1; k <= n; k++) {
        name = order[k];
        split(ms[name], a, " ");
        # 3 values: median via sorting network
        x = a[1]; y = a[2]; z = a[3];
        if (x > y) { t = x; x = y; y = t }
        if (y > z) { t = y; y = z; z = t }
        if (x > y) { t = x; x = y; y = t }
        print name, ops[name], y, sum[name];
      }
    }' "$TMP/$1.1.lines" "$TMP/$1.2.lines" "$TMP/$1.3.lines"
}
median_lines pirbaba > "$TMP/pirbaba.median"
median_lines oracle > "$TMP/oracle.median"

echo "| bench | ops | pirbaba ms (median of 3) | tokio ms (median of 3) | ratio pirbaba/tokio |"
echo "|---|---:|---:|---:|---:|"
paste "$TMP/pirbaba.median" "$TMP/oracle.median" | while read -r name ops p_ms _sum _oname _oops o_ms _osum; do
  ratio=$(awk -v p="$p_ms" -v o="$o_ms" 'BEGIN { if (o <= 0) print "n/a (tokio <1ms)"; else printf "%.2fx", p/o }')
  echo "| $name | $ops | $p_ms | $o_ms | $ratio |"
done
echo "bench_compare: done (median of 3 runs each side; ratios are this-run measurements, no perf gate)"
