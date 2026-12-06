#!/usr/bin/env bash
# Checks that the contracts running on testnet are the ones recorded in
# deployments/testnet.json: fetches each deployed wasm and compares its
# SHA-256 with the recorded hash. Exits non-zero on any mismatch.
source "$(dirname "$0")/lib.sh"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
status=0

check() {
  local label=$1 id=$2 expected=$3
  "$STELLAR" contract fetch --network "$NETWORK" --id "$id" --out-file "$tmp/$label.wasm" >/dev/null
  local actual
  actual=$(shasum -a 256 "$tmp/$label.wasm" | awk '{print $1}')
  if [ "$actual" = "$expected" ]; then
    echo "ok       $label $id"
  else
    echo "MISMATCH $label $id" >&2
    echo "  recorded $expected" >&2
    echo "  on chain $actual" >&2
    status=1
  fi
}

check price-adapter "$(get contracts.price_adapter)" "$(get wasm.price_adapter_sha256)"
check repo-agreement "$(get contracts.repo_agreement)" "$(get wasm.repo_agreement_sha256)"
exit $status
