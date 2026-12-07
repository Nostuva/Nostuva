#!/usr/bin/env bash
set -euo pipefail

config_file=/tmp/relay.toml
cert_mode="${RELAY_CERT_MODE:-letsencrypt}"

fail() {
    echo "relay: $*" >&2
    exit 64
}

[ -n "${RELAY_HOSTNAME:-}" ] || fail "RELAY_HOSTNAME is required"

write_tls_section() {
    case "$cert_mode" in
    letsencrypt)
        [ -n "${RELAY_ACME_CONTACT:-}" ] || fail "RELAY_ACME_CONTACT is required with RELAY_CERT_MODE=letsencrypt"
        cat <<TOML
cert_mode = "LetsEncrypt"
cert_dir = "/data/certs"
contact = "${RELAY_ACME_CONTACT}"
prod_tls = ${RELAY_ACME_PRODUCTION:-true}
TOML
        ;;
    manual)
        [ -r /certs/fullchain.pem ] || fail "RELAY_CERT_MODE=manual needs ./certs/fullchain.pem"
        [ -r /certs/privkey.pem ] || fail "RELAY_CERT_MODE=manual needs ./certs/privkey.pem"
        cat <<TOML
cert_mode = "Manual"
manual_cert_path = "/certs/fullchain.pem"
manual_key_path = "/certs/privkey.pem"
TOML
        ;;
    *)
        fail "RELAY_CERT_MODE must be letsencrypt or manual, got '${cert_mode}'"
        ;;
    esac
}

write_config() {
    cat <<TOML
enable_relay = true
enable_quic_addr_discovery = true
enable_metrics = ${RELAY_METRICS:-false}
http_bind_addr = "0.0.0.0:8080"

[tls]
https_bind_addr = "0.0.0.0:8443"
quic_bind_addr = "0.0.0.0:7842"
hostname = "${RELAY_HOSTNAME}"
TOML
    write_tls_section
    cat <<TOML

[limits]
accept_conn_limit = ${RELAY_ACCEPT_RATE:-20}
accept_conn_burst = ${RELAY_ACCEPT_BURST:-100}

[limits.client.rx]
bytes_per_second = ${RELAY_CLIENT_BYTES_PER_SECOND:-4194304}
max_burst_bytes = ${RELAY_CLIENT_BURST_BYTES:-8388608}
TOML
}

write_config >"$config_file"
exec iroh-relay --config-path "$config_file"
