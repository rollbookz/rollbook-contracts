//! Margin calls, securities and cash margin, excess withdrawal.

use soroban_sdk::{testutils::Address as _, Address};

use super::*;
use crate::RepoError;

#[test]
fn a_price_drop_creates_a_margin_call_that_securities_can_meet() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));

    // Healthy at the start: 1,030,000 x 1.00 x 0.98 = 1,009,400 covers 1,000,000.
    assert_eq!(s.repo.exposure(&id).exposure, -9_400 * TOKEN);
    assert_eq!(
        s.repo.try_issue_margin_call(&s.keeper, &id),
        Err(Ok(RepoError::NoMarginDeficit))
    );

    // NAV falls 3%: 1,030,000 x 0.97 x 0.98 = 979,118. Exposure 20,882.
    s.set_nav(PRICE_ONE * 97 / 100);
    let e = s.repo.exposure(&id);
    assert_eq!(e.exposure, 20_882 * TOKEN);

    // Only the buyer or the keeper may call.
    let stranger = Address::generate(&s.env);
    assert_eq!(
        s.repo.try_issue_margin_call(&stranger, &id),
        Err(Ok(RepoError::Unauthorized))
    );
    assert_eq!(
        s.repo.try_issue_margin_call(&s.seller, &id),
        Err(Ok(RepoError::Unauthorized))
    );

    let call = s.repo.issue_margin_call(&s.keeper, &id);
    assert_eq!(call.amount, 20_882 * TOKEN);
    assert_eq!(call.deadline, s.now() + MARGIN_DEADLINE);
    assert_eq!(
        s.repo.try_issue_margin_call(&s.buyer, &id),
        Err(Ok(RepoError::MarginCallOutstanding))
    );

    // Half the units leave the call open...
    let half = e.units_to_cure / 2;
    s.repo.post_margin(&id, &half);
    let open_call = s.repo.margin_call(&id).unwrap();
    assert!(open_call.covered > 0 && open_call.covered < open_call.amount);

    // ...the rest meets it.
    s.repo.post_margin(&id, &(e.units_to_cure - half));
    assert!(s.repo.margin_call(&id).is_none());
    assert!(s.repo.exposure(&id).exposure <= 0);
    assert_eq!(
        s.repo.repo(&id).collateral_units,
        1_030_000 * TOKEN + e.units_to_cure
    );
}

#[test]
fn cash_margin_meets_a_call_and_is_applied_at_repurchase() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let id = s.open(&terms);
    let buyer_start = s.balance(&s.cash, &s.buyer);

    s.set_nav(PRICE_ONE * 97 / 100);
    let call = s.repo.issue_margin_call(&s.buyer, &id);
    s.repo.post_cash_margin(&id, &call.amount);
    assert!(s.repo.margin_call(&id).is_none());
    assert_eq!(s.balance(&s.cash, &s.contract()), call.amount);

    // At maturity the cash margin is applied to the repurchase price.
    s.advance(30 * DAY);
    let seller_before = s.balance(&s.cash, &s.seller);
    let price = s.repo.repurchase(&id);
    assert_eq!(
        s.balance(&s.cash, &s.seller),
        seller_before - (price - call.amount)
    );
    assert_eq!(s.balance(&s.cash, &s.buyer), buyer_start + price);
    assert_eq!(s.balance(&s.cash, &s.contract()), 0);
}

#[test]
fn deficits_within_the_minimum_transfer_amount_do_not_trigger_a_call() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    // 1,030,000 x 0.99 x 0.98 = 999,306: a deficit of 694, below the 1,000 MTA.
    s.set_nav(PRICE_ONE * 99 / 100);
    assert_eq!(s.repo.exposure(&id).exposure, 694 * TOKEN);
    assert_eq!(
        s.repo.try_issue_margin_call(&s.keeper, &id),
        Err(Ok(RepoError::NoMarginDeficit))
    );
}

#[test]
fn the_seller_can_withdraw_excess_but_not_below_full_cover() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    let seller_fund = s.balance(&s.fund, &s.seller);

    // NAV +5%: 1,030,000 x 1.05 x 0.98 = 1,059,870, an excess of 59,870.
    s.set_nav(PRICE_ONE * 105 / 100);
    let after = s.repo.withdraw_excess(&id, &(50_000 * TOKEN), &0);
    assert!(after.exposure <= 0);
    assert_eq!(s.balance(&s.fund, &s.seller), seller_fund + 50_000 * TOKEN);

    assert_eq!(
        s.repo.try_withdraw_excess(&id, &(10_000 * TOKEN), &0),
        Err(Ok(RepoError::WithdrawalTooLarge))
    );
    assert_eq!(
        s.repo.try_withdraw_excess(&id, &0, &1),
        Err(Ok(RepoError::WithdrawalTooLarge))
    );
}

#[test]
fn withdrawal_is_blocked_while_a_call_is_outstanding() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.set_nav(PRICE_ONE * 97 / 100);
    let call = s.repo.issue_margin_call(&s.keeper, &id);
    s.repo.post_cash_margin(&id, &(call.amount / 2));
    assert_eq!(
        s.repo.try_withdraw_excess(&id, &0, &1),
        Err(Ok(RepoError::MarginCallOutstanding))
    );
}

#[test]
fn a_call_clears_when_the_price_recovers() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.set_nav(PRICE_ONE * 97 / 100);
    s.repo.issue_margin_call(&s.keeper, &id);
    assert!(!s.repo.refresh_margin_call(&id));

    s.advance(60);
    s.set_nav(PRICE_ONE);
    assert!(s.repo.refresh_margin_call(&id));
    assert!(s.repo.margin_call(&id).is_none());
}

#[test]
fn margin_actions_need_a_valid_price() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.adapter.set_frozen(&s.fund, &true);
    assert_eq!(
        s.repo.try_exposure(&id),
        Err(Ok(RepoError::PriceUnavailable))
    );
    assert_eq!(
        s.repo.try_issue_margin_call(&s.keeper, &id),
        Err(Ok(RepoError::PriceUnavailable))
    );
    // Posting margin still works: it can only help the buyer.
    s.repo.post_cash_margin(&id, &TOKEN);
}
