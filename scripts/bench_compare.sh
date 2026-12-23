#!/bin/sh
# Bench compare (Step 9): pirbaba-tokio bench vs real
# Tokio oracle bench mode, same workloads. Checksums
# MUST match exactly (same work done); elapsed times
# are reported with honest ratios and no gate — CI
# runners are noisy and Pirbaba timing is ms-resolution
# (TK5), so a ratio is a measurement of this run, not
# a perf claim. See docs/BENCH.md.
# Usage: ORACLE=tools/oracle/target/release/tokio-oracle \
#        BENCH=examples/bench/bench sh scripts/bench_compare.sh
set -eu
cd "$(dirname "$0")/.."
ORACLE="${ORACLE:-tools/oracle/target/release/tokio-oracle}"
BENCH="${BENCH:-examples/bench/bench}"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

timeout 120 "$BENCH" > "$TMP/pirbaba.bench"
timeout 120 "$ORACLE" bench > "$TMP/oracle.bench"
grep '^BENCH ' "$TMP/pirbaba.bench" > "$TMP/pirbaba.lines"
grep '^BENCH ' "$TMP/oracle.bench" > "$TMP/oracle.lines"
echo "pirbaba bench lines: $(wc -l < "$TMP/pirbaba.lines")"
echo "oracle bench lines:  $(wc -l < "$TMP/oracle.lines")"

# Checksum + ops equality per bench, in order.
awk '{print $2, $3, $5}' "$TMP/pirbaba.lines" > "$TMP/pirbaba.sums"
awk '{print $2, $3, $5}' "$TMP/oracle.lines" > "$TMP/oracle.sums"
if ! diff -u "$TMP/oracle.sums" "$TMP/pirbaba.sums"; then
  echo "FAIL bench_compare: checksum/ops mismatch above"
  exit 1
fi
echo "ok bench checksums exact (same work both sides)"

echo "| bench | ops | pirbaba ms | tokio ms | ratio pirbaba/tokio |"
echo "|---|---:|---:|---:|---:|"
paste "$TMP/pirbaba.lines" "$TMP/oracle.lines" | while read -r _ name ops p_ms _sum _o _oname _oops o_ms _osum; do
  ratio=$(awk -v p="$p_ms" -v o="$o_ms" 'BEGIN { if (o <= 0) print "n/a (tokio <1ms)"; else printf "%.2fx", p/o }')
  echo "| $name | $ops | $p_ms | $o_ms | $ratio |"
done
echo "bench_compare: done (ratios are this-run measurements, no perf gate)"
