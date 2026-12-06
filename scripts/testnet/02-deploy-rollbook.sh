#!/usr/bin/env bash
# Builds and deploys the Rollbook price adapter and repo agreement contracts to
# testnet, then configures them for the test assets from 01-test-assets.sh.
#
# Identities (fresh, rollbook-* only):
#   rollbook-deployer       admin of both contracts
#   rollbook-keeper         keeper role (rolls, margin calls) used by the backend
#   rollbook-nav-publisher  publishes the test NAVs
source "$(dirname "$0")/lib.sh"

ADMIN=rollbook-deployer
ADMIN_G=$(addr $ADMIN)
KEEPER_G=$(addr rollbook-keeper)
PUBLISHER=rollbook-nav-publisher
PUBLISHER_G=$(addr $PUBLISHER)
save identities.admin "$ADMIN_G"
save identities.keeper "$KEEPER_G"
save identities.nav_publisher "$PUBLISHER_G"
save chainlink.proxy "$CHAINLINK_PROXY"
save chainlink.xlm_usd_feed "$XLM_USD_FEED"

TESTUSD=$(get assets.TESTUSD)
TESTMMF=$(get assets.TESTMMF)
TESTRWA=$(get assets.TESTRWA)
XLM=$(get assets.XLM)

# ---------------------------------------------------------------------------
step "Build"
# ---------------------------------------------------------------------------
(cd "$ROOT" && "$STELLAR" contract build >/dev/null)
WASM="$ROOT/target/wasm32v1-none/release"

# ---------------------------------------------------------------------------
step "Deploy"
# ---------------------------------------------------------------------------
if [ -z "$(get contracts.price_adapter)" ]; then
  save contracts.price_adapter "$(deploy $ADMIN rollbook-price-adapter "$WASM/rollbook_price_adapter.wasm" \
    --admin "$ADMIN_G" --chainlink_proxy "$CHAINLINK_PROXY")"
fi
ADAPTER=$(get contracts.price_adapter)

if [ -z "$(get contracts.repo_agreement)" ]; then
  save contracts.repo_agreement "$(deploy $ADMIN rollbook-repo-agreement "$WASM/rollbook_repo_agreement.wasm" \
    --admin "$ADMIN_G" --price_adapter "$ADAPTER" --keeper "$KEEPER_G")"
fi
REPO=$(get contracts.repo_agreement)
echo "price adapter  $ADAPTER"
echo "repo agreement $REPO"

# ---------------------------------------------------------------------------
step "Price configuration"
# ---------------------------------------------------------------------------
# XLM: Chainlink XLM/USD. The testnet feed has a ~24h heartbeat and a 0.5%
# deviation trigger, so allow 25 hours.
invoke --id "$ADAPTER" --source $ADMIN -- set_asset --asset "$XLM" --config "{
  \"mode\": \"Chainlink\", \"quote\": \"USD\", \"feed_id\": \"$XLM_USD_FEED\", \"nav_publisher\": null,
  \"max_feed_age\": 90000, \"max_nav_age\": 0, \"max_deviation_bps\": 0, \"max_nav_move_bps\": 0 }" >/dev/null

# Test fund shares: NAV published by rollbook-nav-publisher. A daily NAV may be
# up to 26 hours old; one update may move it at most 2%.
for asset in "$TESTMMF" "$TESTRWA"; do
  invoke --id "$ADAPTER" --source $ADMIN -- set_asset --asset "$asset" --config "{
    \"mode\": \"Nav\", \"quote\": \"USD\", \"feed_id\": null, \"nav_publisher\": \"$PUBLISHER_G\",
    \"max_feed_age\": 0, \"max_nav_age\": 93600, \"max_deviation_bps\": 0, \"max_nav_move_bps\": 200 }" >/dev/null
done

# Test NAV of 1.00 for both test fund shares (18 decimals).
"$ROOT/scripts/testnet/publish-test-nav.sh"

# ---------------------------------------------------------------------------
step "Allowlists"
# ---------------------------------------------------------------------------
invoke --id "$REPO" --source $ADMIN -- set_cash_asset --token "$TESTUSD" --currency USD --enabled true >/dev/null
invoke --id "$REPO" --source $ADMIN -- set_collateral_asset --token "$TESTMMF" --min_haircut_bps 100 --enabled true >/dev/null
invoke --id "$REPO" --source $ADMIN -- set_collateral_asset --token "$TESTRWA" --min_haircut_bps 100 --enabled true >/dev/null
invoke --id "$REPO" --source $ADMIN -- set_collateral_asset --token "$XLM" --min_haircut_bps 1500 --enabled true >/dev/null

invoke --id "$REPO" --source $ADMIN -- set_counterparty --account "$(addr rollbook-seller)" \
  --name "Rollbook Test Dealer (testnet)" --lei '""' --approved true >/dev/null
invoke --id "$REPO" --source $ADMIN -- set_counterparty --account "$(addr rollbook-buyer)" \
  --name "Rollbook Test Cash Investor (testnet)" --lei '""' --approved true >/dev/null

# ---------------------------------------------------------------------------
step "Register the repo contract as a verified TESTRWA holder"
# ---------------------------------------------------------------------------
# The OpenZeppelin RWA token checks the identity of both sides of a transfer,
# so the issuer must verify the contract that holds collateral. The identity
# contract is owned by the Rollbook operator (rollbook-deployer).
"$ROOT/scripts/testnet/onboard-rwa-holder.sh" repo-agreement "$REPO" $ADMIN

echo
echo "Config: $(invoke --id "$REPO" --source $ADMIN --send=no -- config)"
echo "XLM price check: $(invoke --id "$ADAPTER" --source $ADMIN --send=no -- check --asset "$XLM")"
