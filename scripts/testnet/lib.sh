# Shared helpers for the testnet scripts. Source it; do not run it.
#
# Requirements: Stellar CLI 30.0.1+ on PATH (or set STELLAR=/path/to/stellar),
# jq, openssl, and the rollbook-* identities in the Stellar CLI keystore.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STELLAR="${STELLAR:-stellar}"
NETWORK="testnet"
STATE="$ROOT/deployments/testnet.json"
OZ_CACHE="$ROOT/.cache/stellar-contracts-v0.8.0"
OZ_WASM="$ROOT/testdata/oz-rwa"
# Secrets live outside the repository.
SECRETS_DIR="${ROLLBOOK_SECRETS_DIR:-$ROOT/../.secrets}"

# Chainlink Data Feeds on Stellar testnet (docs.chain.link/data-feeds/stellar).
CHAINLINK_PROXY="CBUF6IADAWPWIDWRTHJNINKXHG2UTIQ6TU2F2HRAXWAI7OT3KJPKK6O4"
XLM_USD_FEED="017be2f55a000332000000000000000000000000000000000000000000000000"

major=$("$STELLAR" --version | head -1 | awk '{print $2}' | cut -d. -f1)
if [ "$major" -lt 30 ]; then
  echo "Stellar CLI 30+ required (found $("$STELLAR" --version | head -1))" >&2
  exit 1
fi

[ -f "$STATE" ] || echo '{"network":"testnet"}' > "$STATE"

# save <dotted.key> <value>: records a value in deployments/testnet.json.
save() {
  local tmp
  tmp=$(mktemp)
  jq --arg k "$1" --arg v "$2" 'setpath($k | split("."); $v)' "$STATE" > "$tmp" && mv "$tmp" "$STATE"
}

# get <dotted.key>: prints a recorded value, or nothing.
get() {
  jq -r --arg k "$1" 'getpath($k | split(".")) // empty' "$STATE"
}

addr() { "$STELLAR" keys address "$1"; }

invoke() { "$STELLAR" contract invoke --network "$NETWORK" "$@"; }

# deploy <source-identity> <alias> <wasm> [constructor args...]
deploy() {
  local source=$1 alias=$2 wasm=$3
  shift 3
  "$STELLAR" contract deploy --network "$NETWORK" --source "$source" --alias "$alias" --wasm "$wasm" -- "$@" | tail -1
}

now() { date +%s; }

step() { printf '\n==> %s\n' "$*"; }
