//! Admin changes affect new business only. A repo that is already open keeps
//! working if its asset is disabled or a party is later un-approved, so the
//! operator can never trap a position.

use super::*;
use crate::{DefaultReason, RepoError, RepoStatus};

#[test]
fn disabling_the_collateral_asset_does_not_stop_valuation_margin_or_repurchase() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));

    s.repo.set_collateral_asset(&s.fund, &100, &false);

    // New repos in the asset are refused...
    assert_eq!(
        s.repo
            .try_propose_repo(&s.seller, &s.terms(RepoKind::Fixed)),
        Err(Ok(RepoError::CollateralNotEnabled))
    );
    // ...but the open one is still valued, margined and closable.
    assert!(s.repo.exposure(&id).exposure < 0);
    s.set_nav(PRICE_ONE * 98 / 100);
    s.repo.issue_margin_call(&s.keeper, &id);
    s.repo.post_margin(&id, &(20_000 * TOKEN));
    s.advance(30 * DAY);
    s.repo.repurchase(&id);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Closed);
}

#[test]
fn revoking_a_counterparty_does_not_block_closing_an_open_repo() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let name = String::from_str(&s.env, "Revoked");
    let lei = String::from_str(&s.env, "");

    s.repo.set_counterparty(&s.seller, &name, &lei, &false);

    assert_eq!(
        s.repo.try_propose_repo(&s.buyer, &s.terms(RepoKind::Fixed)),
        Err(Ok(RepoError::CounterpartyNotApproved))
    );
    s.advance(30 * DAY);
    s.repo.repurchase(&id);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Closed);
}

#[test]
fn a_pending_substitution_returns_to_the_seller_when_the_buyer_closes_out() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let alt_before = s.balance(&s.alt, &s.seller);

    // The seller offers new collateral, then misses a margin call.
    s.repo
        .request_substitution(&id, &s.alt, &(540_000 * TOKEN), &500);
    s.set_nav(PRICE_ONE * 98 / 100);
    s.repo.issue_margin_call(&s.keeper, &id);
    s.advance(MARGIN_DEADLINE + 1);
    s.set_nav(PRICE_ONE * 98 / 100);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::MarginFailure);

    s.repo.declare_default(&id);

    // The escrowed substitute is not part of the close-out; it goes home.
    assert_eq!(s.balance(&s.alt, &s.seller), alt_before);
    assert_eq!(s.balance(&s.alt, &s.contract()), 0);
    assert!(s.repo.substitution(&id).is_none());
}
