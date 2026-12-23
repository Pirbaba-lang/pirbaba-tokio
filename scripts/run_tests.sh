#!/bin/sh
# pirbaba-tokio Step 1 tests: build demo + consumer +
# in-binary cases, then assert stdout / exit codes.
# Usage: PIRBABA=/path/to/pirbaba PIRBABA_HOME=/path/to/pirbaba \
#        sh scripts/run_tests.sh
set -eu
cd "$(dirname "$0")/.."
PIRBABA="${PIRBABA:-pirbaba}"
if [ -z "${PIRBABA_HOME:-}" ]; then
  PIRBABA_HOME=$(dirname "$(command -v "$PIRBABA" 2>/dev/null || echo "$PIRBABA")")
  export PIRBABA_HOME
fi
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
pass=0; fail=0

build_pkg() { # dir
  (cd "$1" && rm -rf vendor pirbaba.lock && "$PIRBABA" fetch >/dev/null && "$PIRBABA" build >/dev/null)
}
for pkg in examples/demo examples/consumer examples/bench tests/cases; do
  if build_pkg "$pkg"; then pass=$((pass+1)); echo "ok build $pkg"
  else fail=$((fail+1)); echo "FAIL build $pkg"; fi
done

check() {
  name=$1; want=$2; out_sub=$3; shift 3
  set +e; timeout 60 "$@" >"$TMP/out" 2>"$TMP/err"; rc=$?; set -e
  ok=1
  [ "$rc" = "$want" ] || ok=0
  if [ "$out_sub" != "-" ]; then grep -qF -- "$out_sub" "$TMP/out" || ok=0; fi
  if [ "$ok" = 1 ]; then pass=$((pass+1)); echo "ok $name"
  else
    fail=$((fail+1)); echo "FAIL $name exit=$rc want=$want"
    echo "-- stdout:"; cat "$TMP/out"; echo "-- stderr:"; cat "$TMP/err"
  fi
}

check "in-binary cases" 0 "PASS " tests/cases/tokio-cases
check "demo" 0 "demo: spawn=22 order=231 mpsc=15 mutex=42 timeout=-1 unbounded=15 udp=42 copy=360 process=219 semmany=3 buf=42 split=42 paused=500 guard=42 afd=42 tcp6=42 env=506 dns6=1 spaused=100 line=205 down=42 udpopt=8 dirall=1 envrm=522 udpsplit=42 sel=10 join=7 local=9 coop=5" examples/demo/demo
check "consumer" 0 "consumer: oneshot=7 notify=1 semaphore=1 elapsed_ok=1 watch=42 duplex=42 dns=1 process=0 buf=42 paused=1 opts=42 guard=42 dns6=1 spaused=100 down=42 perm=416 cflags=513 udpttl=7 uidok=1 udpsplit=2 sel=10 join=9" examples/consumer/consumer

echo "run_tests: $pass passed, $fail failed"
[ "$fail" = 0 ]
