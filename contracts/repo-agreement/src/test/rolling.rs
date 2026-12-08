//! Auto-rolling repos.

use super::*;
use crate::RepoError;

#[test]
fn the_keeper_rolls_hourly_and_capitalises_interest() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Rolling);
    let id = s.open(&terms);
    assert_eq!(s.repo.repo(&id).maturity, START + 3_600);

    // Too early.
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::NotMatured))
    );

    let mut principal = terms.purchase_price;
    for n in 1..=3u32 {
        s.advance(3_600);
        s.set_nav(PRICE_ONE);
        s.repo.roll(&s.keeper, &id);
        principal += accrued(principal, 3_600);
        let repo = s.repo.repo(&id);
        assert_eq!(repo.roll_count, n);
        assert_eq!(repo.principal, principal);
        assert_eq!(repo.maturity, s.now() + 3_600);
    }
    // No tokens moved during the rolls.
    assert_eq!(s.balance(&s.cash, &s.contract()), 0);
}

#[test]
fn either_party_can_stop_rolling_and_the_seller_then_repurchases() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.advance(3_600);
    s.repo.roll(&s.keeper, &id);

    s.repo.stop_rolling(&s.buyer, &id);
    s.advance(3_600);
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::RollingStopped))
    );
    s.repo.repurchase(&id);
}

#[test]
fn rolls_stop_at_the_roll_limit() {
    let s = Setup::new();
    let mut terms = s.terms(RepoKind::Rolling);
    terms.max_rolls = 2;
    let id = s.open(&terms);
    for _ in 0..2 {
        s.advance(3_600);
        s.repo.roll(&s.keeper, &id);
    }
    s.advance(3_600);
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::RollingStopped))
    );
}

#[test]
fn a_roll_into_a_shortfall_opens_a_margin_call() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.advance(3_600);
    s.set_nav(PRICE_ONE * 97 / 100);
    s.repo.roll(&s.keeper, &id);
    let call = s.repo.margin_call(&id).unwrap();
    assert_eq!(call.issued_by, s.contract());
    assert!(call.amount > 0);
}

#[test]
fn an_overdue_margin_call_blocks_the_next_roll() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.set_nav(PRICE_ONE * 97 / 100);
    s.repo.issue_margin_call(&s.keeper, &id);
    s.advance(MARGIN_DEADLINE + 1);
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::MarginCallOverdue))
    );
}

#[test]
fn rolling_needs_a_valid_price_and_an_authorised_caller() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.advance(3 * DAY); // the NAV is now stale
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::PriceUnavailable))
    );
    assert_eq!(
        s.repo.try_roll(&s.admin, &id),
        Err(Ok(RepoError::Unauthorized))
    );
}

#[test]
fn an_unstopped_rolling_repo_is_never_in_repurchase_default() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.advance(10 * 3_600);
    assert_eq!(s.repo.default_reason(&id), crate::DefaultReason::None);
}
