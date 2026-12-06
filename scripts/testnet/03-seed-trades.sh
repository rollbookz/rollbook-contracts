#!/usr/bin/env bash
# Opens a master agreement and three test repos between the two test
# counterparties, one of each kind, so the backend and desk have live
# positions to track.
#
# The master agreement is anchored to the SHA-256 of ICMA's published GMRA
# 2011 text. No executed agreement exists between test accounts, so the
# public template stands in for it; a real deployment hashes the signed copy.
#
# Each repo's trade confirmation is the exact terms JSON, written to
# deployments/confirmations/<label>.json; its SHA-256 is the on-chain
# confirmation_hash, so anyone can verify it.
source "$(dirname "$0")/lib.sh"

REPO=$(get contracts.repo_agreement)
SELLER=rollbook-seller
BUYER=rollbook-buyer
SELLER_G=$(addr $SELLER)
BUYER_G=$(addr $BUYER)
GMRA_URL="https://www.icmagroup.org/assets/documents/Legal/GMRA-2011_2011.04.20_formular_copy-incl-annexes-and-buy-sell-back-annex.pdf"
UNIT=10000000

# ---------------------------------------------------------------------------
step "Master agreement (GMRA 2011)"
# ---------------------------------------------------------------------------
if [ -z "$(get agreements.test_gmra.id)" ]; then
  pdf=$(mktemp)
  curl -sSfL -A "rollbook-testnet-setup" -o "$pdf" "$GMRA_URL"
  HASH=$(shasum -a 256 "$pdf" | awk '{print $1}')
  rm -f "$pdf"
  ID=$(invoke --id "$REPO" --source $SELLER -- propose_agreement \
    --proposer "$SELLER_G" --counterparty "$BUYER_G" \
    --terms "{\"kind\": \"Gmra2011\", \"document_hash\": \"$HASH\", \"margin_deadline_secs\": 3600, \"repurchase_grace_secs\": 1800}" |
    tail -1 | tr -d '"')
  invoke --id "$REPO" --source $BUYER -- sign_agreement --signer "$BUYER_G" --id "$ID" >/dev/null
  save agreements.test_gmra.id "$ID"
  save agreements.test_gmra.document_hash "$HASH"
  save agreements.test_gmra.document_url "$GMRA_URL"
fi
AGREEMENT=$(get agreements.test_gmra.id)
echo "agreement #$AGREEMENT hash $(get agreements.test_gmra.document_hash)"

# ---------------------------------------------------------------------------
# open_repo <label> <proposer> <acceptor> <terms-json-without-confirmation-hash>
# ---------------------------------------------------------------------------
mkdir -p "$ROOT/deployments/confirmations"
open_repo() {
  local label=$1 proposer=$2 acceptor=$3 terms=$4
  if [ -n "$(get "repos.$label.id")" ]; then
    echo "$label already open: repo #$(get "repos.$label.id")"
    return
  fi
  local file="$ROOT/deployments/confirmations/$label.json"
  echo "$terms" | jq -S . > "$file"
  local hash
  hash=$(shasum -a 256 "$file" | awk '{print $1}')
  local full
  full=$(jq -c --arg h "$hash" '. + {confirmation_hash: $h}' "$file")

  local id
  id=$(invoke --id "$REPO" --source "$proposer" -- propose_repo --proposer "$(addr "$proposer")" --terms "$full" |
    tail -1 | tr -d '"')
  invoke --id "$REPO" --source "$acceptor" -- accept_repo --id "$id" >/dev/null
  save "repos.$label.id" "$id"
  save "repos.$label.confirmation_hash" "$hash"
  echo "$label: repo #$id open (proposed by $proposer, accepted by $acceptor)"
}

EXPIRES=$(( $(now) + 3600 ))
TESTUSD=$(get assets.TESTUSD)

step "Rolling hourly repo: TESTUSD against TESTMMF (SAC)"
open_repo rolling-testmmf $SELLER $BUYER "{
  \"agreement_id\": $AGREEMENT, \"seller\": \"$SELLER_G\", \"buyer\": \"$BUYER_G\",
  \"kind\": \"Rolling\", \"cash_asset\": \"$TESTUSD\", \"purchase_price\": \"$((100000 * UNIT))\",
  \"rate_bps\": 400, \"day_count\": \"Act360\",
  \"collateral_asset\": \"$(get assets.TESTMMF)\", \"collateral_units\": \"$((103000 * UNIT))\",
  \"margin_method\": \"Haircut\", \"margin_bps\": 200, \"min_transfer\": \"$((100 * UNIT))\",
  \"term_secs\": 3600, \"notice_secs\": 0, \"max_rolls\": 0, \"early_termination\": false,
  \"expires_at\": $EXPIRES }"

step "Fixed 7-day repo: TESTUSD against TESTRWA (OpenZeppelin RWA), proposed by the cash side"
open_repo fixed-testrwa $BUYER $SELLER "{
  \"agreement_id\": $AGREEMENT, \"seller\": \"$SELLER_G\", \"buyer\": \"$BUYER_G\",
  \"kind\": \"Fixed\", \"cash_asset\": \"$TESTUSD\", \"purchase_price\": \"$((50000 * UNIT))\",
  \"rate_bps\": 425, \"day_count\": \"Act360\",
  \"collateral_asset\": \"$(get assets.TESTRWA)\", \"collateral_units\": \"$((52000 * UNIT))\",
  \"margin_method\": \"Haircut\", \"margin_bps\": 200, \"min_transfer\": \"$((100 * UNIT))\",
  \"term_secs\": 604800, \"notice_secs\": 0, \"max_rolls\": 0, \"early_termination\": true,
  \"expires_at\": $EXPIRES }"

step "Open repo: TESTUSD against XLM (Chainlink XLM/USD), MRA-style margin ratio"
open_repo open-xlm $SELLER $BUYER "{
  \"agreement_id\": $AGREEMENT, \"seller\": \"$SELLER_G\", \"buyer\": \"$BUYER_G\",
  \"kind\": \"Open\", \"cash_asset\": \"$TESTUSD\", \"purchase_price\": \"$((100 * UNIT))\",
  \"rate_bps\": 500, \"day_count\": \"Act360\",
  \"collateral_asset\": \"$(get assets.XLM)\", \"collateral_units\": \"$((1200 * UNIT))\",
  \"margin_method\": \"MarginRatio\", \"margin_bps\": 12000, \"min_transfer\": \"$((1 * UNIT))\",
  \"term_secs\": 0, \"notice_secs\": 86400, \"max_rolls\": 0, \"early_termination\": false,
  \"expires_at\": $EXPIRES }"

step "Live exposure"
for label in rolling-testmmf fixed-testrwa open-xlm; do
  echo "$label: $(invoke --id "$REPO" --source $BUYER --send=no -- exposure --id "$(get "repos.$label.id")")"
done
