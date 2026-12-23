#!/bin/sh
# Differential compare: pirbaba-tokio cases vs real
# Tokio 1.55.0 oracle. SCENARIO lines must match exactly,
# except the one documented divergence
# builder_workers_actual (real Tokio honours 4 workers;
# Pirbaba's executor is single-thread, so 1). That
# divergence is asserted explicitly, not silently dropped.
# Usage: ORACLE=tools/oracle/target/release/tokio-oracle \
#        CASES=tests/cases/tokio-cases sh scripts/oracle_compare.sh
set -eu
cd "$(dirname "$0")/.."
ORACLE="${ORACLE:-tools/oracle/target/release/tokio-oracle}"
CASES="${CASES:-tests/cases/tokio-cases}"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

timeout 60 "$CASES" > "$TMP/pirbaba.out"
timeout 60 "$ORACLE" > "$TMP/oracle.out"
grep '^SCENARIO ' "$TMP/pirbaba.out" > "$TMP/pirbaba.scenarios"
grep '^SCENARIO ' "$TMP/oracle.out" > "$TMP/oracle.scenarios"
echo "pirbaba scenarios: $(wc -l < "$TMP/pirbaba.scenarios")"
echo "oracle scenarios:  $(wc -l < "$TMP/oracle.scenarios")"

# Documented divergence, asserted both ways.
grep -qx 'SCENARIO builder_workers_actual=1' "$TMP/pirbaba.scenarios"
grep -qx 'SCENARIO builder_workers_actual=4' "$TMP/oracle.scenarios"
echo "ok documented divergence builder_workers_actual pirbaba=1 oracle=4"

grep -v '^SCENARIO builder_workers_actual=' "$TMP/pirbaba.scenarios" > "$TMP/pirbaba.cmp"
grep -v '^SCENARIO builder_workers_actual=' "$TMP/oracle.scenarios" > "$TMP/oracle.cmp"
if diff -u "$TMP/oracle.cmp" "$TMP/pirbaba.cmp"; then
  echo "oracle_compare: $(wc -l < "$TMP/pirbaba.cmp") scenarios exact, 1 documented divergence"
else
  echo "FAIL oracle_compare: scenario mismatch above"
  exit 1
fi
