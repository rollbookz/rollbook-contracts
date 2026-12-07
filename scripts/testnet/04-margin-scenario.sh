#!/usr/bin/env bash
# Runs a real margin call on testnet against the rolling TESTMMF repo (repo
# "rolling-testmmf" from 03-seed-trades.sh):
#
#   1. the test NAV falls 2% (the most one update may move it),
#   2. the repo is now short, so the keeper issues a margin call,
#   3. the seller posts collateral margin, which meets the call,
#   4. the NAV is restored to 1.00 and the seller withdraws the excess.
#
# TESTMMF is a test asset with no underlying fund; the NAV moves are test
# inputs, not market data. Every step prints its transaction result.
source "$(dirname "$0")/lib.sh"

REPO=$(get contracts.repo_agreement)
ADAPTER=$(get contracts.price_adapter)
ID=$(get repos.rolling-testmmf.id)
ASSET=$(get assets.TESTMMF)
KEEPER=rollbook-keeper
SELLER=rollbook-seller
SELLER_G=$(addr $SELLER)
KEEPER_G=$(addr $KEEPER)
PUBLISHER=rollbook-nav-publisher

nav() { # nav <value in 18 decimals>
  invoke --id "$ADAPTER" --source $PUBLISHER -- publish_nav \
    --asset "$ASSET" --value "$1" --as_of "$(( $(now) - 30 ))" >/dev/null
}
exposure() { invoke --id "$REPO" --source $KEEPER --send=no -- exposure --id "$ID"; }

step "Refresh the test NAV at 1.00 (it goes stale after 26 hours)"
nav 1000000000000000000

step "Before: exposure at NAV 1.00"
exposure | jq -c '{market_value, adjusted_value, exposure, units_to_cure}'

step "NAV falls 2% to 0.98"
nav 980000000000000000
EXPOSURE=$(exposure)
echo "$EXPOSURE" | jq -c '{market_value, adjusted_value, exposure, units_to_cure}'
CURE=$(echo "$EXPOSURE" | jq -r '.units_to_cure')
if [ "$CURE" = "0" ]; then
  echo "no deficit at this size; nothing to call" >&2
  exit 1
fi

step "Keeper issues the margin call"
invoke --id "$REPO" --source $KEEPER -- issue_margin_call --caller "$KEEPER_G" --id "$ID" | jq -c .

step "Seller posts the units needed to cure"
# Post a little over the quoted amount so rounding can not leave a sliver open.
POST=$(( CURE + CURE / 100 ))
invoke --id "$REPO" --source $SELLER -- post_margin --id "$ID" --units "$POST" >/dev/null
echo "posted $POST units"
echo "margin call after posting: $(invoke --id "$REPO" --source $KEEPER --send=no -- margin_call --id "$ID")"

step "NAV recovers to 1.00 and the seller withdraws the excess"
# 0.98 -> 1.00 is a 2.04% move, over the adapter's 2% per-update limit, so
# recover in two steps.
nav 999600000000000000
nav 1000000000000000000
EXCESS=$(exposure | jq -r '.exposure')
echo "exposure now: $EXCESS (negative = seller excess)"
invoke --id "$REPO" --source $SELLER -- withdraw_excess --id "$ID" --units "$POST" --cash 0 | jq -c '{exposure}'
