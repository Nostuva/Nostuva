#!/usr/bin/env bash
set -euo pipefail

relay_url="${1:?usage: relay/check-relay.sh <relay-url> [relay-ca.der]}"
ca_der="${2:-}"
seconds="${CHECK_SECONDS:-30}"
log_dir="${CHECK_LOG_DIR:-$(mktemp -d)}"
mkdir -p "$log_dir"
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
test_name="sync::transport::relay_tests::probe::relay_probe"

build_probe() {
    cd "$repo_root/src-tauri"
    cargo test --lib --no-run >"$log_dir/build.log" 2>&1 || { tail -n 30 "$log_dir/build.log" >&2; exit 1; }
    local binary
    binary="$(grep -o 'target/debug/deps/app_lib-[0-9a-f]*' "$log_dir/build.log" | tail -n1)"
    echo "$PWD/$binary"
}

run_endpoint() {
    local probe_bin="$1" name="$2" peer="$3" device="$4"
    env PROBE_NAME="$name" PROBE_PEER="$peer" PROBE_SEED=7 PROBE_DEVICE="$device" \
        PROBE_SECONDS="$seconds" PROBE_EXPECT=relayed PROBE_RELAY_ONLY=1 \
        PROBE_RELAY_URL="$relay_url" ${ca_der:+NOSTUVA_TEST_RELAY_CA_DER="$ca_der"} \
        "$probe_bin" --ignored --exact "$test_name" --nocapture >"$log_dir/endpoint-$name.log" 2>&1
}

probe_bin="$(build_probe)"
run_endpoint "$probe_bin" a b 0 &
first=$!
run_endpoint "$probe_bin" b a 1 &
second=$!

status=0
wait "$first" || status=1
wait "$second" || status=1

grep -h "^PROBE" "$log_dir"/endpoint-*.log
echo "logs: $log_dir"
if [ "$status" -eq 0 ]; then
    echo "OK: two endpoints connected through $relay_url and only ever used the relayed path"
else
    echo "FAILED: see $log_dir/endpoint-a.log and endpoint-b.log" >&2
fi
exit "$status"
