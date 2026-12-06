#!/usr/bin/env bash
# Publishes the TEST NAV (1.00 USD per share) for TESTMMF and TESTRWA.
# These are test assets with no underlying fund; the NAV is a fixed test value
# so that margin and close-out logic can run against the NAV price path.
# The NAV must be re-published at least every 26 hours (max_nav_age); the
# backend keeper does this when ROLLBOOK_PUBLISH_TEST_NAV is enabled.
source "$(dirname "$0")/lib.sh"

ADAPTER=$(get contracts.price_adapter)
ONE="1000000000000000000"
# Ledger time can trail the wall clock slightly; stay a little behind it.
AS_OF=$(( $(now) - 30 ))

for code in TESTMMF TESTRWA; do
  invoke --id "$ADAPTER" --source rollbook-nav-publisher -- publish_nav \
    --asset "$(get "assets.$code")" --value "$ONE" --as_of "$AS_OF" >/dev/null
  echo "$code test NAV 1.00 published (as_of $AS_OF)"
done
