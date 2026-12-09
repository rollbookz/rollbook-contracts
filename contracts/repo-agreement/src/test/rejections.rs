//! Calls the contract must refuse, and the error each one returns.

use super::*;
use crate::RepoError;

fn gmra_terms(s: &Setup, margin_deadline_secs: u64) -> AgreementTerms {
    AgreementTerms {
        kind: AgreementKind::Gmra2011,
        document_hash: BytesN::from_array(&s.env, &[7; 32]),
        margin_deadline_secs,
        repurchase_grace_secs: GRACE,
    }
}

#[test]
fn unknown_ids_are_reported_by_kind() {
    let s = Setup::new();
    assert_eq!(
        s.repo.try_agreement(&99),
        Err(Ok(RepoError::AgreementNotFound))
    );
    assert_eq!(s.repo.try_repo(&99), Err(Ok(RepoError::RepoNotFound)));
    assert_eq!(s.repo.try_exposure(&99), Err(Ok(RepoError::RepoNotFound)));
    assert_eq!(
        s.repo.try_cancel_repo(&99),
        Err(Ok(RepoError::RepoNotFound))
    );
}

#[test]
fn an_agreement_needs_a_margin_deadline() {
    let s = Setup::new();
    let before = s.repo.agreement_count();
    assert_eq!(
        s.repo
            .try_propose_agreement(&s.seller, &s.buyer, &gmra_terms(&s, 0)),
        Err(Ok(RepoError::InvalidAgreementTerms))
    );
    // A refused proposal leaves nothing behind.
    assert_eq!(s.repo.agreement_count(), before);
    s.repo
        .propose_agreement(&s.seller, &s.buyer, &gmra_terms(&s, MARGIN_DEADLINE));
    assert_eq!(s.repo.agreement_count(), before + 1);
}

#[test]
fn an_agreement_is_between_two_different_approved_parties() {
    let s = Setup::new();
    let terms = gmra_terms(&s, MARGIN_DEADLINE);
    assert_eq!(
        s.repo.try_propose_agreement(&s.seller, &s.seller, &terms),
        Err(Ok(RepoError::SameParty))
    );
    let stranger = Address::generate(&s.env);
    assert_eq!(
        s.repo.try_propose_agreement(&s.seller, &stranger, &terms),
        Err(Ok(RepoError::CounterpartyNotApproved))
    );
    assert_eq!(
        s.repo.try_propose_agreement(&stranger, &s.buyer, &terms),
        Err(Ok(RepoError::CounterpartyNotApproved))
    );
}

#[test]
fn actions_for_one_repo_kind_are_refused_on_the_others() {
    let s = Setup::new();
    let fixed = s.open(&s.terms(RepoKind::Fixed));
    s.advance(3_600);
    assert_eq!(
        s.repo.try_roll(&s.keeper, &fixed),
        Err(Ok(RepoError::WrongKind))
    );
    assert_eq!(
        s.repo.try_stop_rolling(&s.seller, &fixed),
        Err(Ok(RepoError::WrongKind))
    );
    assert_eq!(
        s.repo.try_demand_termination(&s.seller, &fixed),
        Err(Ok(RepoError::WrongKind))
    );

    let rolling = s.open(&s.terms(RepoKind::Rolling));
    assert_eq!(
        s.repo.try_demand_termination(&s.seller, &rolling),
        Err(Ok(RepoError::WrongKind))
    );
}

#[test]
fn rolling_can_only_be_stopped_once() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.repo.stop_rolling(&s.seller, &id);
    assert_eq!(
        s.repo.try_stop_rolling(&s.buyer, &id),
        Err(Ok(RepoError::InvalidStatus))
    );
}

#[test]
fn only_a_defaulted_repo_can_be_claimed_against() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Fixed));
    assert_eq!(
        s.repo.try_claim_close_out(&id),
        Err(Ok(RepoError::InvalidStatus))
    );
}
