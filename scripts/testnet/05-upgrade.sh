#!/usr/bin/env bash
# Upgrades the deployed price adapter and repo agreement to the code in this
# checkout, in place: same contract addresses, same storage, new wasm.
#
# Uploads each wasm, calls the contract's admin-only `upgrade`, checks the
# deployed version, and records the new wasm hashes in
# deployments/testnet.json. A contract whose code is already current is
# skipped.
#
# Only upgrade to code whose storage layout is compatible with the deployed
# version: `upgrade` swaps the code and keeps every stored entry as it is.
source "$(dirname "$0")/lib.sh"

ADMIN=rollbook-deployer
(cd "$ROOT" && "$STELLAR" contract build >/dev/null)
WASM="$ROOT/target/wasm32v1-none/release"

upgrade() {
  local label=$1 key=$2 file=$3
  local id hash recorded
  id=$(get "contracts.$key")
  hash=$(shasum -a 256 "$WASM/$file" | awk '{print $1}')
  recorded=$(get "wasm.${key}_sha256")
  if [ "$hash" = "$recorded" ]; then
    echo "$label already runs $hash"
    return
  fi
  "$STELLAR" contract upload --network "$NETWORK" --source "$ADMIN" --wasm "$WASM/$file" >/dev/null
  invoke --id "$id" --source "$ADMIN" -- upgrade --new_wasm_hash "$hash" >/dev/null
  save "wasm.${key}_sha256" "$hash"
  echo "$label upgraded to $hash, version $(invoke --id "$id" --source "$ADMIN" --send=no -- version)"
}

step "Upgrade"
upgrade "price adapter" price_adapter rollbook_price_adapter.wasm
upgrade "repo agreement" repo_agreement rollbook_repo_agreement.wasm

step "Verify"
"$ROOT/scripts/testnet/verify-deployment.sh"
