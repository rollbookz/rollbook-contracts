//! Proposing, accepting (DvP), repurchasing and the access rules around them.

use soroban_sdk::{testutils::Address as _, Address, String};

use super::*;
use crate::{AgreementStatus, RepoError, RepoStatus};

#[test]
fn seller_proposes_buyer_accepts_and_seller_repurchases_at_maturity() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let seller_cash = s.balance(&s.cash, &s.seller);
    let buyer_cash = s.balance(&s.cash, &s.buyer);
    let seller_fund = s.balance(&s.fund, &s.seller);

    // Proposal escrows the seller's collateral.
    let id = s.repo.propose_repo(&s.seller, &terms);
    assert_eq!(s.balance(&s.fund, &s.contract()), terms.collateral_units);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Proposed);

    // Acceptance settles both legs at once.
    s.repo.accept_repo(&id);
    let repo = s.repo.repo(&id);
    assert_eq!(repo.status, RepoStatus::Active);
    assert_eq!(repo.maturity, START + 30 * DAY);
    assert_eq!(
        s.balance(&s.cash, &s.seller),
        seller_cash + terms.purchase_price
    );
    assert_eq!(
        s.balance(&s.cash, &s.buyer),
        buyer_cash - terms.purchase_price
    );
    assert_eq!(s.balance(&s.fund, &s.contract()), terms.collateral_units);

    // Thirty days later the seller repurchases.
    s.advance(30 * DAY);
    let expected = terms.purchase_price + accrued(terms.purchase_price, 30 * DAY);
    assert_eq!(s.repo.repurchase_price(&id), expected);
    let paid = s.repo.repurchase(&id);
    assert_eq!(paid, expected);

    assert_eq!(s.repo.repo(&id).status, RepoStatus::Closed);
    assert_eq!(
        s.balance(&s.cash, &s.buyer),
        buyer_cash - terms.purchase_price + expected
    );
    assert_eq!(s.balance(&s.fund, &s.seller), seller_fund);
    assert_eq!(s.balance(&s.fund, &s.contract()), 0);
    assert_eq!(s.balance(&s.cash, &s.contract()), 0);
}

#[test]
fn buyer_proposes_with_cash_in_escrow_and_seller_accepts() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    let seller_cash = s.balance(&s.cash, &s.seller);

    let id = s.repo.propose_repo(&s.buyer, &terms);
    assert_eq!(s.balance(&s.cash, &s.contract()), terms.purchase_price);

    s.repo.accept_repo(&id);
    assert_eq!(s.balance(&s.cash, &s.contract()), 0);
    assert_eq!(
        s.balance(&s.cash, &s.seller),
        seller_cash + terms.purchase_price
    );
    assert_eq!(s.balance(&s.fund, &s.contract()), terms.collateral_units);
}

#[test]
fn cancelling_a_proposal_refunds_the_escrow() {
    let s = Setup::new();
    let before = s.balance(&s.fund, &s.seller);
    let id = s.repo.propose_repo(&s.seller, &s.terms(RepoKind::Fixed));
    s.repo.cancel_repo(&id);
    assert_eq!(s.balance(&s.fund, &s.seller), before);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Cancelled);
    assert_eq!(
        s.repo.try_accept_repo(&id),
        Err(Ok(RepoError::InvalidStatus))
    );
}

#[test]
fn an_expired_proposal_cannot_be_accepted() {
    let s = Setup::new();
    let id = s.repo.propose_repo(&s.seller, &s.terms(RepoKind::Fixed));
    s.advance(DAY + 1);
    assert_eq!(
        s.repo.try_accept_repo(&id),
        Err(Ok(RepoError::ProposalExpired))
    );
}

#[test]
fn acceptance_checks_initial_margin_at_a_live_price() {
    let s = Setup::new();
    let id = s.repo.propose_repo(&s.seller, &s.terms(RepoKind::Fixed));
    let buyer_cash = s.balance(&s.cash, &s.buyer);

    // NAV falls 3% before acceptance: 1,030,000 x 0.97 x 0.98 < 1,000,000.
    s.set_nav(PRICE_ONE * 97 / 100);
    assert_eq!(
        s.repo.try_accept_repo(&id),
        Err(Ok(RepoError::InsufficientCollateral))
    );
    // Nothing moved.
    assert_eq!(s.balance(&s.cash, &s.buyer), buyer_cash);
    assert_eq!(s.repo.repo(&id).status, RepoStatus::Proposed);
}

#[test]
fn acceptance_fails_on_a_stale_price() {
    let s = Setup::new();
    let mut terms = s.terms(RepoKind::Fixed);
    terms.expires_at = START + 5 * DAY;
    let id = s.repo.propose_repo(&s.seller, &terms);
    s.advance(3 * DAY); // NAV max age is 2 days
    assert_eq!(
        s.repo.try_accept_repo(&id),
        Err(Ok(RepoError::PriceUnavailable))
    );
}

#[test]
fn fixed_repos_close_at_maturity_unless_early_termination_was_agreed() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.advance(10 * DAY);
    assert_eq!(s.repo.try_repurchase(&id), Err(Ok(RepoError::NotMatured)));

    let mut terms = s.terms(RepoKind::Fixed);
    terms.early_termination = true;
    terms.expires_at = s.now() + DAY;
    s.set_nav(PRICE_ONE);
    let id2 = s.open(&terms);
    s.advance(DAY);
    let expected = terms.purchase_price + accrued(terms.purchase_price, DAY);
    assert_eq!(s.repo.repurchase(&id2), expected);
}

#[test]
fn only_approved_counterparties_can_trade() {
    let s = Setup::new();
    let outsider = Address::generate(&s.env);
    let mut terms = s.terms(RepoKind::Fixed);
    terms.buyer = outsider.clone();
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &terms),
        Err(Ok(RepoError::CounterpartyNotApproved))
    );

    // Approved, but not party to the agreement.
    s.repo.set_counterparty(
        &outsider,
        &String::from_str(&s.env, "Test Bank C"),
        &String::from_str(&s.env, ""),
        &true,
    );
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &terms),
        Err(Ok(RepoError::AgreementPartyMismatch))
    );

    // Revoking an approval blocks acceptance of a pending proposal.
    let id = s.repo.propose_repo(&s.seller, &s.terms(RepoKind::Fixed));
    s.repo.set_counterparty(
        &s.buyer,
        &String::from_str(&s.env, "Test Fund B"),
        &String::from_str(&s.env, ""),
        &false,
    );
    assert_eq!(
        s.repo.try_accept_repo(&id),
        Err(Ok(RepoError::CounterpartyNotApproved))
    );
}

#[test]
fn the_proposer_must_be_a_party_and_cannot_accept_its_own_proposal() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Fixed);
    assert_eq!(
        s.repo.try_propose_repo(&s.admin, &terms),
        Err(Ok(RepoError::Unauthorized))
    );
    let id = s.repo.propose_repo(&s.seller, &terms);
    s.repo.accept_repo(&id);
    // The acceptor's auth was the buyer's, not the seller's.
    let auths = s.env.auths();
    assert_eq!(auths[0].0, s.buyer);
}

#[test]
fn trades_need_an_active_agreement() {
    let s = Setup::new();
    let doc = BytesN::from_array(&s.env, &[3u8; 32]);
    let unsigned = s.repo.propose_agreement(
        &s.buyer,
        &s.seller,
        &AgreementTerms {
            kind: AgreementKind::Mra1996,
            document_hash: doc,
            margin_deadline_secs: MARGIN_DEADLINE,
            repurchase_grace_secs: GRACE,
        },
    );
    let mut terms = s.terms(RepoKind::Fixed);
    terms.agreement_id = unsigned;
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &terms),
        Err(Ok(RepoError::AgreementNotActive))
    );

    // Only the counterparty can sign.
    assert_eq!(
        s.repo.try_sign_agreement(&s.buyer, &unsigned),
        Err(Ok(RepoError::Unauthorized))
    );
    s.repo.sign_agreement(&s.seller, &unsigned);
    assert_eq!(s.repo.agreement(&unsigned).status, AgreementStatus::Active);
    s.repo.propose_repo(&s.seller, &terms);

    // A terminated agreement takes no new repos.
    s.repo.terminate_agreement(&s.buyer, &unsigned);
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &terms),
        Err(Ok(RepoError::AgreementNotActive))
    );
}

#[test]
fn terms_are_validated() {
    let s = Setup::new();

    let mut t = s.terms(RepoKind::Fixed);
    t.margin_bps = 50; // below the asset's 1% floor
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::InvalidMargin))
    );

    let mut t = s.terms(RepoKind::Open);
    t.term_secs = 3_600;
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::InvalidSchedule))
    );

    let mut t = s.terms(RepoKind::Fixed);
    t.purchase_price = 0;
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::InvalidAmount))
    );

    let mut t = s.terms(RepoKind::Fixed);
    t.rate_bps = 200_000;
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::InvalidRate))
    );

    let mut t = s.terms(RepoKind::Fixed);
    t.buyer = s.seller.clone();
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::SameParty))
    );

    let mut t = s.terms(RepoKind::Fixed);
    t.cash_asset = s.fund.clone();
    assert_eq!(
        s.repo.try_propose_repo(&s.seller, &t),
        Err(Ok(RepoError::CashAssetNotEnabled))
    );
}

#[test]
fn pause_blocks_new_business_but_not_repurchase() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.repo.set_paused(&true);
    assert_eq!(
        s.repo
            .try_propose_repo(&s.seller, &s.terms(RepoKind::Fixed)),
        Err(Ok(RepoError::Paused))
    );
    s.advance(30 * DAY);
    s.repo.repurchase(&id);
}

#[test]
fn negative_rates_lower_the_repurchase_price() {
    let s = Setup::new();
    let mut terms = s.terms(RepoKind::Fixed);
    terms.rate_bps = -50;
    let id = s.open(&terms);
    s.advance(30 * DAY);
    let price = s.repo.repurchase_price(&id);
    assert!(price < terms.purchase_price);
    assert_eq!(
        price,
        terms.purchase_price
            - terms.purchase_price * 50 * (30 * DAY) as i128 / (10_000 * 360 * 86_400)
    );
}

#[test]
fn margin_ratio_method_follows_gmra_option_a() {
    let s = Setup::new();
    let mut terms = s.terms(RepoKind::Fixed);
    terms.margin_method = MarginMethod::MarginRatio;
    terms.margin_bps = 10_250; // 102.5%: needs MV >= 1,025,000
    let id = s.open(&terms);
    let e = s.repo.exposure(&id);
    // R x MR - MV = 1,025,000 - 1,030,000 = -5,000 (seller has excess).
    assert_eq!(e.exposure, -5_000 * TOKEN);

    terms.collateral_units = 1_020_000 * TOKEN;
    assert_eq!(
        s.repo
            .try_accept_repo(&s.repo.propose_repo(&s.seller, &terms)),
        Err(Ok(RepoError::InsufficientCollateral))
    );
}

#[test]
fn open_repos_close_any_time_and_terminate_on_notice() {
    let s = Setup::new();
    let terms = s.terms(RepoKind::Open);
    let id = s.open(&terms);
    assert_eq!(s.repo.repo(&id).maturity, 0);

    // The buyer demands termination: the date is now + one day notice.
    s.advance(5 * DAY);
    let date = s.repo.demand_termination(&s.buyer, &id);
    assert_eq!(date, s.now() + DAY);
    assert_eq!(s.repo.repo(&id).maturity, date);

    // The seller can repurchase before the date.
    s.advance(3_600);
    let expected = terms.purchase_price + accrued(terms.purchase_price, 5 * DAY + 3_600);
    assert_eq!(s.repo.repurchase(&id), expected);
}

#[test]
fn ttl_can_be_extended_by_anyone() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    s.repo.extend_ttl(&id);
    assert_eq!(s.repo.try_extend_ttl(&99), Err(Ok(RepoError::RepoNotFound)));
}

#[test]
fn both_contracts_report_the_crate_version() {
    let s = Setup::new();
    let expected = String::from_str(&s.env, env!("CARGO_PKG_VERSION"));
    assert_eq!(s.repo.version(), expected);
    assert_eq!(s.adapter.version(), expected);
}
