//! Collateral substitution with buyer consent.

use super::*;
use crate::RepoError;

#[test]
fn the_buyer_approves_a_substitution_and_collateral_swaps_atomically() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let seller_fund = s.balance(&s.fund, &s.seller);
    let seller_alt = s.balance(&s.alt, &s.seller);

    // The alternative asset trades at 2.00 with a 5% haircut:
    // 540,000 x 2.00 x 0.95 = 1,026,000 covers 1,000,000.
    let new_units = 540_000 * TOKEN;
    s.repo.request_substitution(&id, &s.alt, &new_units, &500);
    assert_eq!(s.balance(&s.alt, &s.contract()), new_units);
    assert_eq!(s.repo.repo(&id).collateral_asset, s.fund);

    let after = s.repo.approve_substitution(&id);
    assert!(after.exposure <= 0);
    let repo = s.repo.repo(&id);
    assert_eq!(repo.collateral_asset, s.alt);
    assert_eq!(repo.collateral_units, new_units);
    assert_eq!(repo.margin_bps, 500);
    assert_eq!(
        s.balance(&s.fund, &s.seller),
        seller_fund + 1_030_000 * TOKEN
    );
    assert_eq!(s.balance(&s.alt, &s.seller), seller_alt - new_units);
    assert_eq!(s.balance(&s.fund, &s.contract()), 0);
}

#[test]
fn insufficient_new_collateral_is_refused_at_approval() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    // 500,000 x 2.00 x 0.95 = 950,000 < 1,000,000.
    s.repo
        .request_substitution(&id, &s.alt, &(500_000 * TOKEN), &500);
    assert_eq!(
        s.repo.try_approve_substitution(&id),
        Err(Ok(RepoError::InsufficientCollateral))
    );
}

#[test]
fn the_buyer_can_reject_and_the_escrow_returns() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let before = s.balance(&s.alt, &s.seller);
    s.repo
        .request_substitution(&id, &s.alt, &(540_000 * TOKEN), &500);
    assert_eq!(
        s.repo.try_request_substitution(&id, &s.alt, &TOKEN, &500),
        Err(Ok(RepoError::SubstitutionPending))
    );
    s.repo.cancel_substitution(&s.buyer, &id);
    assert_eq!(s.balance(&s.alt, &s.seller), before);
    assert!(s.repo.substitution(&id).is_none());
}

#[test]
fn substitution_rules() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    assert_eq!(
        s.repo.try_request_substitution(&id, &s.fund, &TOKEN, &200),
        Err(Ok(RepoError::SameCollateral))
    );
    // Below the alternative asset's 5% haircut floor.
    assert_eq!(
        s.repo.try_request_substitution(&id, &s.alt, &TOKEN, &200),
        Err(Ok(RepoError::InvalidMargin))
    );
    assert_eq!(
        s.repo.try_approve_substitution(&id),
        Err(Ok(RepoError::NoSubstitutionPending))
    );
}

#[test]
fn a_pending_substitution_is_returned_on_repurchase() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let before = s.balance(&s.alt, &s.seller);
    s.repo
        .request_substitution(&id, &s.alt, &(540_000 * TOKEN), &500);
    s.advance(30 * DAY);
    s.repo.repurchase(&id);
    assert_eq!(s.balance(&s.alt, &s.seller), before);
    assert_eq!(s.balance(&s.alt, &s.contract()), 0);
}
