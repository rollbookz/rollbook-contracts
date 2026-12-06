#!/usr/bin/env bash
# Gives an account (wallet or contract) a verified identity in the TESTRWA
# OpenZeppelin identity stack, so the RWA token will let it hold shares.
#
# usage: onboard-rwa-holder.sh <label> <account-address> <identity-owner>
#   label           short name, used for the CLI alias and the state file
#   account-address the G... or C... address that will hold TESTRWA
#   identity-owner  Stellar CLI identity that owns the identity contract and
#                   adds claims to it (the holder itself, or its operator for a
#                   contract such as the Rollbook repo contract)
source "$(dirname "$0")/lib.sh"

LABEL=$1
ACCOUNT=$2
OWNER=$3
RWA_ADMIN=rollbook-rwa-admin
RWA_ADMIN_G=$(addr $RWA_ADMIN)

if [ -n "$(get "rwa.identities.$LABEL")" ]; then
  echo "$LABEL already onboarded: $(get "rwa.identities.$LABEL")"
  exit 0
fi

CLAIM_SECRET=$(cat "$SECRETS_DIR/rollbook-rwa-claim-signer.hex")

# OpenZeppelin's rwa-sign-claim tool (v0.8.0) inherits `authors` from a
# workspace that does not define it, so build a standalone copy.
SIGN_CLAIM="$ROOT/.cache/rwa-sign-claim"
if [ ! -d "$SIGN_CLAIM" ]; then
  cp -R "$OZ_CACHE/examples/rwa/sign-claim" "$SIGN_CLAIM"
  sed -i.bak -e '/^authors.workspace = true$/d' -e '/^\[package.metadata.stellar\]$/,/^cargo_inherit = true$/d' "$SIGN_CLAIM/Cargo.toml"
  printf '\n[workspace]\n' >> "$SIGN_CLAIM/Cargo.toml"
  rm -f "$SIGN_CLAIM/Cargo.toml.bak"
fi
CLAIM_ISSUER=$(get rwa.claim_issuer)
REGISTRY=$(get rwa.identity_registry)

IDENTITY=$(deploy $RWA_ADMIN "rollbook-rwa-identity-$LABEL" "$OZ_WASM/rwa_identity_example.wasm" \
  --owner "$(addr "$OWNER")")

for topic in 1 2; do
  signed=$(cargo run -q --manifest-path "$SIGN_CLAIM/Cargo.toml" -- \
    --secret-key "$CLAIM_SECRET" --claim-issuer "$CLAIM_ISSUER" --identity "$IDENTITY" --claim-topic $topic)
  data=$(echo "$signed" | awk '/^--data/ {print $2}')
  signature=$(echo "$signed" | awk '/^--signature/ {print $2}')
  invoke --id "$IDENTITY" --source "$OWNER" -- add_claim \
    --topic $topic --scheme 101 --issuer "$CLAIM_ISSUER" \
    --signature "$signature" --data "$data" \
    --uri "https://github.com/rollbookz/rollbook-contracts#testnet-test-assets" >/dev/null
done

# Test profile: an organisation (country code is a test value).
PROFILE='[{"map": [{"key": {"symbol": "country"}, "val": {"vec": [{"symbol": "Organization"}, {"vec": [{"symbol": "Incorporation"}, {"u32": 840}]}]}}, {"key": {"symbol": "metadata"}, "val": "void"}]}]'
invoke --id "$REGISTRY" --source $RWA_ADMIN -- add_identity \
  --account "$ACCOUNT" --identity "$IDENTITY" --initial_profiles "$PROFILE" --operator "$RWA_ADMIN_G" >/dev/null

save "rwa.identities.$LABEL" "$IDENTITY"
echo "$LABEL ($ACCOUNT) verified with identity $IDENTITY"
