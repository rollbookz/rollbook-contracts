#!/usr/bin/env bash
# Creates the TEST assets Rollbook trades on testnet. None of them has value
# or an underlying asset; every name says TEST.
#
# - TESTUSD  classic asset + SAC: the cash leg (stands in for a USD stablecoin)
# - TESTMMF  classic asset + SAC: a test money-market-fund share (collateral)
# - TESTRWA  OpenZeppelin RWA token with OpenZeppelin's full identity stack
#            (claim topics, claim issuer, identity registry, verifier,
#            compliance): a test tokenized-fund share (collateral)
#
# Identities used (all fresh, rollbook-* only):
#   rollbook-test-issuer  issues TESTUSD and TESTMMF
#   rollbook-rwa-admin    admin/manager of the TESTRWA contracts
#   rollbook-seller       test dealer (collateral provider)
#   rollbook-buyer        test cash investor
#   rollbook-deployer     pays for SAC deployment
source "$(dirname "$0")/lib.sh"

ISSUER=rollbook-test-issuer
ISSUER_G=$(addr $ISSUER)
SELLER=rollbook-seller
BUYER=rollbook-buyer
RWA_ADMIN=rollbook-rwa-admin
RWA_ADMIN_G=$(addr $RWA_ADMIN)
UNIT=10000000 # 7 decimals

save identities.test_issuer "$ISSUER_G"
save identities.rwa_admin "$RWA_ADMIN_G"
save identities.seller "$(addr $SELLER)"
save identities.buyer "$(addr $BUYER)"

# ---------------------------------------------------------------------------
step "Classic test assets: trustlines, issuance, SACs"
# ---------------------------------------------------------------------------
if [ -z "$(get assets.TESTUSD)" ]; then
  for code in TESTUSD TESTMMF; do
    for who in $SELLER $BUYER; do
      "$STELLAR" tx new change-trust --network $NETWORK --source $who --line "$code:$ISSUER_G" >/dev/null
    done
  done
  pay() {
    "$STELLAR" tx new payment --network $NETWORK --source $ISSUER \
      --destination "$(addr "$1")" --asset "$2:$ISSUER_G" --amount "$3" >/dev/null
  }
  pay $BUYER TESTUSD $((10000000 * UNIT))
  pay $SELLER TESTUSD $((1000000 * UNIT))
  pay $SELLER TESTMMF $((5000000 * UNIT))

  for code in TESTUSD TESTMMF; do
    "$STELLAR" contract asset deploy --network $NETWORK --source rollbook-deployer \
      --asset "$code:$ISSUER_G" >/dev/null 2>&1 || true
    save "assets.$code" "$("$STELLAR" contract id asset --network $NETWORK --asset "$code:$ISSUER_G")"
  done
fi
save assets.XLM "$("$STELLAR" contract id asset --network $NETWORK --asset native)"
echo "TESTUSD $(get assets.TESTUSD)"
echo "TESTMMF $(get assets.TESTMMF)"
echo "XLM     $(get assets.XLM)"

# ---------------------------------------------------------------------------
step "OpenZeppelin RWA stack for TESTRWA"
# ---------------------------------------------------------------------------
[ -d "$OZ_CACHE" ] || "$ROOT/scripts/build-oz-rwa.sh"

# A fresh Ed25519 key signs the test KYC/AML claims. It is created once and
# kept outside the repository.
mkdir -p "$SECRETS_DIR"
CLAIM_KEY_FILE="$SECRETS_DIR/rollbook-rwa-claim-signer.hex"
if [ ! -f "$CLAIM_KEY_FILE" ]; then
  (umask 077 && openssl rand -hex 32 > "$CLAIM_KEY_FILE")
fi
CLAIM_SECRET=$(cat "$CLAIM_KEY_FILE")
CLAIM_PUBLIC=$(printf '302e020100300506032b657004220420%s' "$CLAIM_SECRET" | xxd -r -p |
  openssl pkey -inform DER -pubout -outform DER | tail -c 32 | xxd -p -c 64)
save rwa.claim_signer_public_key "$CLAIM_PUBLIC"

if [ -z "$(get rwa.token)" ]; then
  CTI=$(deploy $RWA_ADMIN rollbook-rwa-claim-topics "$OZ_WASM/rwa_claim_topics_and_issuers_example.wasm" \
    --admin "$RWA_ADMIN_G" --manager "$RWA_ADMIN_G")
  save rwa.claim_topics_and_issuers "$CTI"
  # Topic 1 = KYC, topic 2 = AML (the convention in OpenZeppelin's guide).
  for topic in 1 2; do
    invoke --id "$CTI" --source $RWA_ADMIN -- add_claim_topic --claim_topic $topic --operator "$RWA_ADMIN_G" >/dev/null
  done

  CLAIM_ISSUER=$(deploy $RWA_ADMIN rollbook-rwa-claim-issuer "$OZ_WASM/rwa_claim_issuer_example.wasm" \
    --owner "$RWA_ADMIN_G")
  save rwa.claim_issuer "$CLAIM_ISSUER"
  invoke --id "$CTI" --source $RWA_ADMIN -- add_trusted_issuer \
    --trusted_issuer "$CLAIM_ISSUER" --claim_topics '[1, 2]' --operator "$RWA_ADMIN_G" >/dev/null
  for topic in 1 2; do
    invoke --id "$CLAIM_ISSUER" --source $RWA_ADMIN -- allow_key \
      --public_key "$CLAIM_PUBLIC" --registry "$CTI" --claim_topic $topic >/dev/null
  done

  REGISTRY=$(deploy $RWA_ADMIN rollbook-rwa-identity-registry "$OZ_WASM/rwa_identity_registry_example.wasm" \
    --admin "$RWA_ADMIN_G" --manager "$RWA_ADMIN_G")
  save rwa.identity_registry "$REGISTRY"

  VERIFIER=$(deploy $RWA_ADMIN rollbook-rwa-identity-verifier "$OZ_WASM/rwa_identity_verifier_example.wasm" \
    --admin "$RWA_ADMIN_G" --manager "$RWA_ADMIN_G" \
    --identity_registry_storage "$REGISTRY" --claim_topics_and_issuers "$CTI")
  save rwa.identity_verifier "$VERIFIER"

  COMPLIANCE=$(deploy $RWA_ADMIN rollbook-rwa-compliance "$OZ_WASM/rwa_compliance_example.wasm" \
    --admin "$RWA_ADMIN_G" --manager "$RWA_ADMIN_G")
  save rwa.compliance "$COMPLIANCE"

  TOKEN=$(deploy $RWA_ADMIN rollbook-rwa-token "$OZ_WASM/rwa_token_example.wasm" \
    --name "Rollbook Test Fund Share (TEST ONLY)" --symbol TESTRWA \
    --admin "$RWA_ADMIN_G" --manager "$RWA_ADMIN_G" \
    --compliance "$COMPLIANCE" --identity_verifier "$VERIFIER")
  invoke --id "$REGISTRY" --source $RWA_ADMIN -- bind_token --token "$TOKEN" --operator "$RWA_ADMIN_G" >/dev/null
  invoke --id "$COMPLIANCE" --source $RWA_ADMIN -- bind_token --token "$TOKEN" --operator "$RWA_ADMIN_G" >/dev/null
  save rwa.token "$TOKEN"
  save assets.TESTRWA "$TOKEN"
fi
echo "TESTRWA $(get assets.TESTRWA)"

# ---------------------------------------------------------------------------
step "Verified identities for the test counterparties"
# ---------------------------------------------------------------------------
"$ROOT/scripts/testnet/onboard-rwa-holder.sh" seller "$(addr $SELLER)" $SELLER
"$ROOT/scripts/testnet/onboard-rwa-holder.sh" buyer "$(addr $BUYER)" $BUYER

if [ -z "$(get rwa.minted_to_seller)" ]; then
  invoke --id "$(get rwa.token)" --source $RWA_ADMIN -- mint \
    --to "$(addr $SELLER)" --amount $((2000000 * UNIT)) --operator "$RWA_ADMIN_G" >/dev/null
  save rwa.minted_to_seller "$((2000000 * UNIT))"
fi
echo "Seller TESTRWA balance: $(invoke --id "$(get rwa.token)" --source $SELLER --send=no -- balance --account "$(addr $SELLER)")"
