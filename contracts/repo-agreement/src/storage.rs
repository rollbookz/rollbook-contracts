//! Storage keys and helpers.
//!
//! * Instance storage: contract-wide settings and counters.
//! * Persistent storage: one entry per agreement, repo, counterparty, asset,
//!   margin call, pending substitution and close-out.
//!
//! Every entry has a time-to-live (TTL). Entries are extended whenever they
//! are read or written, and anyone can call `extend_ttl` for a quiet repo.

use soroban_sdk::{contracttype, Address, Env};

use crate::errors::RepoError;
use crate::types::{
    CashAsset, CloseOut, CollateralAsset, Config, Counterparty, MarginCall, MasterAgreement,
    PendingSubstitution, Repo,
};

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Config,
    NextAgreementId,
    NextRepoId,
    Agreement(u64),
    Counterparty(Address),
    Cash(Address),
    Collateral(Address),
    Repo(u64),
    MarginCall(u64),
    Substitution(u64),
    CloseOut(u64),
}

const DAY_IN_LEDGERS: u32 = 17_280;
const BUMP_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;
const BUMP_TO: u32 = 120 * DAY_IN_LEDGERS;

fn bump_to(env: &Env) -> u32 {
    core::cmp::min(BUMP_TO, env.storage().max_ttl())
}

pub fn extend_instance(env: &Env) {
    let to = bump_to(env);
    env.storage().instance().extend_ttl(to / 4, to);
}

fn extend(env: &Env, key: &DataKey) {
    let to = bump_to(env);
    env.storage()
        .persistent()
        .extend_ttl(key, core::cmp::min(BUMP_THRESHOLD, to / 2), to);
}

fn get<V: soroban_sdk::TryFromVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey) -> Option<V> {
    let value = env.storage().persistent().get(key);
    if value.is_some() {
        extend(env, key);
    }
    value
}

fn set<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey, value: &V) {
    env.storage().persistent().set(key, value);
    extend(env, key);
}

// --- config ---

pub fn config(env: &Env) -> Config {
    env.storage().instance().get(&DataKey::Config).unwrap()
}

pub fn set_config(env: &Env, config: &Config) {
    env.storage().instance().set(&DataKey::Config, config);
    extend_instance(env);
}

/// Returns the next id for a counter and advances it. Ids start at 1.
pub fn next_id(env: &Env, key: DataKey) -> u64 {
    let id: u64 = env.storage().instance().get(&key).unwrap_or(1);
    env.storage().instance().set(&key, &(id + 1));
    id
}

pub fn count(env: &Env, key: DataKey) -> u64 {
    let next: u64 = env.storage().instance().get(&key).unwrap_or(1);
    next - 1
}

// --- allowlists ---

pub fn counterparty(env: &Env, account: &Address) -> Option<Counterparty> {
    get(env, &DataKey::Counterparty(account.clone()))
}

pub fn set_counterparty(env: &Env, account: &Address, info: &Counterparty) {
    set(env, &DataKey::Counterparty(account.clone()), info);
}

pub fn require_approved(env: &Env, account: &Address) -> Result<(), RepoError> {
    match counterparty(env, account) {
        Some(info) if info.approved => Ok(()),
        _ => Err(RepoError::CounterpartyNotApproved),
    }
}

pub fn cash_asset(env: &Env, token: &Address) -> Option<CashAsset> {
    get(env, &DataKey::Cash(token.clone()))
}

pub fn set_cash_asset(env: &Env, token: &Address, info: &CashAsset) {
    set(env, &DataKey::Cash(token.clone()), info);
}

pub fn collateral_asset(env: &Env, token: &Address) -> Option<CollateralAsset> {
    get(env, &DataKey::Collateral(token.clone()))
}

pub fn set_collateral_asset(env: &Env, token: &Address, info: &CollateralAsset) {
    set(env, &DataKey::Collateral(token.clone()), info);
}

// --- agreements ---

pub fn agreement(env: &Env, id: u64) -> Result<MasterAgreement, RepoError> {
    get(env, &DataKey::Agreement(id)).ok_or(RepoError::AgreementNotFound)
}

pub fn set_agreement(env: &Env, agreement: &MasterAgreement) {
    set(env, &DataKey::Agreement(agreement.id), agreement);
}

// --- repos ---

pub fn repo(env: &Env, id: u64) -> Result<Repo, RepoError> {
    get(env, &DataKey::Repo(id)).ok_or(RepoError::RepoNotFound)
}

pub fn set_repo(env: &Env, repo: &Repo) {
    set(env, &DataKey::Repo(repo.id), repo);
}

pub fn margin_call(env: &Env, id: u64) -> Option<MarginCall> {
    get(env, &DataKey::MarginCall(id))
}

pub fn set_margin_call(env: &Env, id: u64, call: &MarginCall) {
    set(env, &DataKey::MarginCall(id), call);
}

pub fn clear_margin_call(env: &Env, id: u64) {
    env.storage().persistent().remove(&DataKey::MarginCall(id));
}

pub fn substitution(env: &Env, id: u64) -> Option<PendingSubstitution> {
    get(env, &DataKey::Substitution(id))
}

pub fn set_substitution(env: &Env, id: u64, pending: &PendingSubstitution) {
    set(env, &DataKey::Substitution(id), pending);
}

pub fn clear_substitution(env: &Env, id: u64) {
    env.storage()
        .persistent()
        .remove(&DataKey::Substitution(id));
}

pub fn close_out(env: &Env, id: u64) -> Option<CloseOut> {
    get(env, &DataKey::CloseOut(id))
}

pub fn set_close_out(env: &Env, id: u64, record: &CloseOut) {
    set(env, &DataKey::CloseOut(id), record);
}

/// Extends every entry that belongs to a repo.
pub fn extend_repo(env: &Env, id: u64) {
    for key in [
        DataKey::Repo(id),
        DataKey::MarginCall(id),
        DataKey::Substitution(id),
        DataKey::CloseOut(id),
    ] {
        if env.storage().persistent().has(&key) {
            extend(env, &key);
        }
    }
}
