//! Admin role changes: handing over roles and what the pause switch covers.

use super::*;
use crate::RepoError;

#[test]
fn rotating_the_keeper_moves_the_right_to_roll() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.advance(3_600);

    let new_keeper = Address::generate(&s.env);
    s.repo.set_keeper(&new_keeper);
    assert_eq!(s.repo.config().keeper, new_keeper);

    // The old keeper is now a stranger to the repo; the new one may roll it.
    assert_eq!(
        s.repo.try_roll(&s.keeper, &id),
        Err(Ok(RepoError::Unauthorized))
    );
    s.repo.roll(&new_keeper, &id);
    assert_eq!(s.repo.repo(&id).roll_count, 1);
}

#[test]
fn the_parties_can_still_roll_after_the_keeper_is_replaced() {
    let s = Setup::new();
    let id = s.open(&s.terms(RepoKind::Rolling));
    s.repo.set_keeper(&Address::generate(&s.env));
    s.advance(3_600);
    // The keeper adds no power the parties do not already have.
    s.repo.roll(&s.buyer, &id);
    assert_eq!(s.repo.repo(&id).roll_count, 1);
}

#[test]
fn set_admin_hands_over_the_role_and_keeps_other_settings() {
    let s = Setup::new();
    let before = s.repo.config();
    let next = Address::generate(&s.env);
    s.repo.set_admin(&next);

    let after = s.repo.config();
    assert_eq!(after.admin, next);
    assert_eq!(after.keeper, before.keeper);
    assert_eq!(after.price_adapter, before.price_adapter);
    assert!(!after.paused);
}

#[test]
fn pause_stops_acceptance_and_rolls_but_not_cancellation() {
    let s = Setup::new();

    // One proposal waiting to be accepted, one rolling repo that will be due.
    let proposal = s.repo.propose_repo(&s.seller, &s.terms(RepoKind::Fixed));
    let rolling = s.open(&s.terms(RepoKind::Rolling));
    s.advance(3_600);
    s.repo.set_paused(&true);

    assert_eq!(
        s.repo.try_accept_repo(&proposal),
        Err(Ok(RepoError::Paused))
    );
    assert_eq!(
        s.repo.try_roll(&s.keeper, &rolling),
        Err(Ok(RepoError::Paused))
    );

    // Unwinding stays open: the proposer can still take back their escrow.
    s.repo.cancel_repo(&proposal);

    // And business resumes once the admin unpauses.
    s.repo.set_paused(&false);
    s.repo.roll(&s.keeper, &rolling);
}
