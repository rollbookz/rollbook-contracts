//! Events of Default and close-out.

use super::*;
use crate::{DefaultReason, RepoError, RepoStatus};

#[test]
fn missed_margin_call_lets_the_buyer_close_out_against_the_collateral() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let id = s.open(&terms);
    let buyer_fund = s.balance(&s.fund, &s.buyer);
    let seller_fund = s.balance(&s.fund, &s.seller);

    s.set_nav(PRICE_ONE * 98 / 100);
    s.repo.issue_margin_call(&s.keeper, &id);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::None);
    assert_eq!(
        s.repo.try_declare_default(&id),
        Err(Ok(RepoError::NotInDefault))
    );

    // The deadline passes with nothing delivered.
    s.advance(MARGIN_DEADLINE + 1);
    s.set_nav(PRICE_ONE * 98 / 100);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::MarginFailure);

    let record = s.repo.declare_default(&id);
    let owed = terms.purchase_price + accrued(terms.purchase_price, MARGIN_DEADLINE + 1);
    assert_eq!(record.reason, DefaultReason::MarginFailure);
    assert_eq!(record.repurchase_price, owed);

    // NAV 0.98: 1,030,000 x 0.98 = 1,009,400 market value, so the haircut
    // buffer is gone but the collateral still covers what is owed.
    // The buyer gets collateral worth what it is owed at 0.98 (rounded up);
    // the seller gets the rest back.
    let expected_units = (owed * 100 + 97) / 98; // ceil(owed / 0.98) in 7-decimal units
    assert_eq!(record.units_to_buyer, expected_units);
    assert_eq!(record.units_to_seller, 1_030_000 * TOKEN - expected_units);
    assert_eq!(record.shortfall, 0);
    assert_eq!(s.balance(&s.fund, &s.buyer), buyer_fund + expected_units);
    assert_eq!(
        s.balance(&s.fund, &s.seller),
        seller_fund + record.units_to_seller
    );
    assert_eq!(s.balance(&s.fund, &s.contract()), 0);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Defaulted);
    assert_eq!(s.repo.close_out(&id).unwrap(), record);
}

#[test]
fn meeting_the_call_late_but_before_the_buyer_acts_cures_the_default() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.set_nav(PRICE_ONE * 97 / 100);
    let call = s.repo.issue_margin_call(&s.keeper, &id);
    s.advance(MARGIN_DEADLINE + 1);
    s.set_nav(PRICE_ONE * 97 / 100);
    s.repo.post_cash_margin(&id, &call.amount);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::None);
}

#[test]
fn missed_repurchase_with_crashed_collateral_records_a_shortfall() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let id = s.open(&terms);
    let buyer_fund = s.balance(&s.fund, &s.buyer);

    // Maturity plus grace passes without a repurchase, and the NAV has halved.
    s.advance(30 * DAY + GRACE + 1);
    s.adapter.override_nav(&s.fund, &(PRICE_ONE / 2), &s.now());
    assert_eq!(s.repo.default_reason(&id), DefaultReason::RepurchaseFailure);

    let record = s.repo.declare_default(&id);
    let owed = terms.purchase_price + accrued(terms.purchase_price, 30 * DAY + GRACE + 1);
    assert_eq!(record.units_to_buyer, 1_030_000 * TOKEN);
    assert_eq!(record.units_to_seller, 0);
    assert_eq!(record.shortfall, owed - 515_000 * TOKEN);
    assert_eq!(s.balance(&s.fund, &s.buyer), buyer_fund + 1_030_000 * TOKEN);
}

#[test]
fn repurchase_default_waits_for_the_grace_period() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.advance(30 * DAY + GRACE);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::None);
    s.advance(1);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::RepurchaseFailure);
}

#[test]
fn cash_margin_is_applied_first_in_a_close_out() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let id = s.open(&terms);
    s.repo.post_cash_margin(&id, &(100_000 * TOKEN));

    s.advance(30 * DAY + GRACE + 1);
    s.set_nav(PRICE_ONE);
    let record = s.repo.declare_default(&id);
    assert_eq!(record.cash_applied, 100_000 * TOKEN);
    assert_eq!(record.cash_returned, 0);
    let owed = terms.purchase_price + accrued(terms.purchase_price, 30 * DAY + GRACE + 1);
    assert_eq!(record.units_to_buyer, owed - 100_000 * TOKEN); // price 1.00, same decimals
}

#[test]
fn an_open_repo_defaults_after_notice_and_grace() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Open));
    s.advance(10 * DAY);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::None);
    s.repo.demand_termination(&s.buyer, &id);
    s.advance(DAY + GRACE + 1);
    assert_eq!(s.repo.default_reason(&id), DefaultReason::RepurchaseFailure);
}

#[test]
fn close_out_needs_a_valid_price() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.advance(30 * DAY + GRACE + 1);
    // NAV is stale (published at the start).
    assert_eq!(
        s.repo.try_declare_default(&id),
        Err(Ok(RepoError::PriceUnavailable))
    );
}
