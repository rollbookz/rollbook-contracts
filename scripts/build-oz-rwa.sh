#!/usr/bin/env bash
# Builds OpenZeppelin's RWA example contracts (stellar-contracts v0.8.0) and
# copies the wasm files to testdata/oz-rwa. The repo tests load the token and
# compliance wasm to prove Rollbook works with a real OpenZeppelin RWA token;
# the testnet setup script deploys the full identity stack from the same files.
#
# Requires: git, Rust with the wasm32v1-none target, Stellar CLI 30+.
set -euo pipefail

OZ_TAG="v0.8.0"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE="$ROOT/.cache/stellar-contracts-$OZ_TAG"
OUT="$ROOT/testdata/oz-rwa"

if [ ! -d "$CACHE" ]; then
  git clone --depth 1 --branch "$OZ_TAG" https://github.com/OpenZeppelin/stellar-contracts.git "$CACHE"
fi

PACKAGES=(
  rwa-claim-topics-and-issuers-example
  rwa-claim-issuer-example
  rwa-identity-example
  rwa-identity-registry-example
  rwa-identity-verifier-example
  rwa-compliance-example
  rwa-token-example
)

cd "$CACHE"
for pkg in "${PACKAGES[@]}"; do
  stellar contract build --package "$pkg"
done

mkdir -p "$OUT"
for pkg in "${PACKAGES[@]}"; do
  wasm="${pkg//-/_}.wasm"
  cp "target/wasm32v1-none/release/$wasm" "$OUT/$wasm"
done

cd "$OUT"
shasum -a 256 ./*.wasm > SHA256SUMS
echo "OpenZeppelin stellar-contracts $OZ_TAG RWA examples written to $OUT"
