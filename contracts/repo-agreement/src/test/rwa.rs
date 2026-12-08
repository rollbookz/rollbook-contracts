//! Rollbook with an OpenZeppelin `stellar-contracts` RWA token as collateral.
//!
//! The token and compliance contracts are OpenZeppelin's own example wasm
//! (v0.8.0, built by `scripts/build-oz-rwa.sh`). The identity verifier is a
//! small allowlist stand-in for OpenZeppelin's claim-based identity stack; the
//! token only needs `verify_identity` and `recovery_target`. The testnet setup
//! script deploys the full OpenZeppelin identity stack instead.

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, String};

use super::*;
use crate::{DefaultReason, RepoStatus};

mod oz_token {
    soroban_sdk::contractimport!(file = "../../testdata/oz-rwa/rwa_token_example.wasm");
}

mod oz_compliance {
    soroban_sdk::contractimport!(file = "../../testdata/oz-rwa/rwa_compliance_example.wasm");
}

/// Test identity verifier: an address is verified once `allow`ed.
#[contract]
pub struct AllowlistVerifier;

#[contractimpl]
impl AllowlistVerifier {
    pub fn allow(env: Env, account: Address) {
        env.storage().instance().set(&account, &true);
    }

    pub fn verify_identity(env: Env, account: Address) {
        if !env.storage().instance().has(&account) {
            panic!("identity not verified");
        }
    }

    pub fn recovery_target(_env: Env, _old_account: Address) -> Option<Address> {
        None
    }
}

struct Rwa<'a> {
    token: oz_token::Client<'a>,
    verifier: AllowlistVerifierClient<'a>,
}

/// Deploys an OpenZeppelin RWA token clearly labelled as a test asset,
/// verifies both counterparties, mints to the seller and configures its price.
fn deploy_rwa<'a>(s: &Setup<'a>) -> Rwa<'a> {
    let env = &s.env;
    let compliance_id = env.register(oz_compliance::WASM, (s.admin.clone(), s.admin.clone()));
    let verifier_id = env.register(AllowlistVerifier, ());
    let token_id = env.register(
        oz_token::WASM,
        (
            String::from_str(env, "Rollbook Test Fund Share (TEST ONLY)"),
            String::from_str(env, "TESTRWA"),
            s.admin.clone(),
            s.admin.clone(),
            compliance_id.clone(),
            verifier_id.clone(),
        ),
    );
    oz_compliance::Client::new(env, &compliance_id).bind_token(&token_id, &s.admin);

    let verifier = AllowlistVerifierClient::new(env, &verifier_id);
    verifier.allow(&s.seller);
    verifier.allow(&s.buyer);

    let token = oz_token::Client::new(env, &token_id);
    token.mint(&s.seller, &(2_000_000 * TOKEN), &s.admin);

    s.adapter.set_asset(
        &token_id,
        &AssetPriceConfig {
            mode: PriceMode::Nav,
            quote: symbol_short!("USD"),
            feed_id: None,
            nav_publisher: Some(s.publisher.clone()),
            max_feed_age: 0,
            max_nav_age: 2 * DAY,
            max_deviation_bps: 0,
            max_nav_move_bps: 0,
        },
    );
    s.adapter.publish_nav(&token_id, &PRICE_ONE, &START);
    s.repo.set_collateral_asset(&token_id, &100, &true);

    Rwa { token, verifier }
}

fn rwa_terms(s: &Setup, token: &Address) -> RepoTerms {
    let mut terms = s.terms(RepoKind::Fixed);
    terms.collateral_asset = token.clone();
    terms
}

#[test]
fn the_issuer_must_verify_the_repo_contract_before_it_can_hold_rwa_collateral() {
    let s = Setup::new();
    let rwa = deploy_rwa(&s);
    let terms = rwa_terms(&s, &rwa.token.address);

    // The RWA token refuses to move shares to an unverified holder.
    assert!(s.repo.try_propose_repo(&s.seller, &terms).is_err());
    assert_eq!(rwa.token.balance(&s.seller), 2_000_000 * TOKEN);

    // Once the issuer registers the Rollbook contract, the repo works.
    rwa.verifier.allow(&s.contract());
    let id = s.open(&terms);
    assert_eq!(rwa.token.balance(&s.contract()), terms.collateral_units);

    s.advance(30 * DAY);
    s.repo.repurchase(&id);
    assert_eq!(rwa.token.balance(&s.seller), 2_000_000 * TOKEN);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Closed);
}

#[test]
fn a_frozen_seller_cannot_block_the_buyers_close_out() {
    let s = Setup::new();
    let rwa = deploy_rwa(&s);
    rwa.verifier.allow(&s.contract());
    let terms = rwa_terms(&s, &rwa.token.address);
    let id = s.open(&terms);

    // The seller misses the repurchase, and the issuer freezes the seller.
    s.advance(30 * DAY + GRACE + 1);
    s.adapter
        .publish_nav(&rwa.token.address, &PRICE_ONE, &s.now());
    rwa.token.set_address_frozen(&s.seller, &true, &s.admin);

    let record = s.repo.declare_default(&id);
    assert_eq!(record.reason, DefaultReason::RepurchaseFailure);
    assert_eq!(rwa.token.balance(&s.buyer), record.units_to_buyer);
    // The seller's surplus could not be delivered, so it waits in the contract.
    assert!(record.units_to_seller > 0);
    assert_eq!(record.seller_units_pending, record.units_to_seller);
    assert_eq!(rwa.token.balance(&s.contract()), record.units_to_seller);

    // After the issuer unfreezes the seller, the surplus can be claimed.
    rwa.token.set_address_frozen(&s.seller, &false, &s.admin);
    s.repo.claim_close_out(&id);
    assert_eq!(rwa.token.balance(&s.contract()), 0);
    assert_eq!(
        rwa.token.balance(&s.seller),
        2_000_000 * TOKEN - terms.collateral_units + record.units_to_seller
    );
    assert_eq!(s.repo.close_out(&id).unwrap().seller_units_pending, 0);
}
