//! Storage keys and time-to-live (TTL) helpers.
//!
//! Soroban storage entries expire unless their TTL is extended. Instance
//! storage holds small contract-wide settings; persistent storage holds one
//! entry per asset.

use soroban_sdk::{contracttype, Address, Env};

use crate::types::{AssetPriceConfig, NavPoint};

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    ChainlinkProxy,
    Config(Address),
    Frozen(Address),
    Nav(Address),
}

/// Ledgers close roughly every 5 seconds, so about 17,280 per day.
const DAY_IN_LEDGERS: u32 = 17_280;
const BUMP_THRESHOLD: u32 = 30 * DAY_IN_LEDGERS;
const BUMP_TO: u32 = 120 * DAY_IN_LEDGERS;

/// Never ask for more than the network's maximum TTL.
fn bump_to(env: &Env) -> u32 {
    core::cmp::min(BUMP_TO, env.storage().max_ttl())
}

pub fn extend_instance(env: &Env) {
    let to = bump_to(env);
    env.storage().instance().extend_ttl(to / 4, to);
}

fn extend_persistent(env: &Env, key: &DataKey) {
    let to = bump_to(env);
    env.storage()
        .persistent()
        .extend_ttl(key, core::cmp::min(BUMP_THRESHOLD, to / 2), to);
}

pub fn admin(env: &Env) -> Address {
    env.storage().instance().get(&DataKey::Admin).unwrap()
}

pub fn set_admin(env: &Env, admin: &Address) {
    env.storage().instance().set(&DataKey::Admin, admin);
}

pub fn chainlink_proxy(env: &Env) -> Address {
    env.storage()
        .instance()
        .get(&DataKey::ChainlinkProxy)
        .unwrap()
}

pub fn set_chainlink_proxy(env: &Env, proxy: &Address) {
    env.storage()
        .instance()
        .set(&DataKey::ChainlinkProxy, proxy);
}

pub fn config(env: &Env, asset: &Address) -> Option<AssetPriceConfig> {
    let key = DataKey::Config(asset.clone());
    let value = env.storage().persistent().get(&key);
    if value.is_some() {
        extend_persistent(env, &key);
    }
    value
}

pub fn set_config(env: &Env, asset: &Address, config: &AssetPriceConfig) {
    let key = DataKey::Config(asset.clone());
    env.storage().persistent().set(&key, config);
    extend_persistent(env, &key);
}

pub fn remove_config(env: &Env, asset: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::Config(asset.clone()));
    env.storage()
        .persistent()
        .remove(&DataKey::Frozen(asset.clone()));
    env.storage()
        .persistent()
        .remove(&DataKey::Nav(asset.clone()));
}

pub fn is_frozen(env: &Env, asset: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&DataKey::Frozen(asset.clone()))
        .unwrap_or(false)
}

pub fn set_frozen(env: &Env, asset: &Address, frozen: bool) {
    let key = DataKey::Frozen(asset.clone());
    if frozen {
        env.storage().persistent().set(&key, &true);
        extend_persistent(env, &key);
    } else {
        env.storage().persistent().remove(&key);
    }
}

pub fn nav(env: &Env, asset: &Address) -> Option<NavPoint> {
    let key = DataKey::Nav(asset.clone());
    let value = env.storage().persistent().get(&key);
    if value.is_some() {
        extend_persistent(env, &key);
    }
    value
}

pub fn set_nav(env: &Env, asset: &Address, point: &NavPoint) {
    let key = DataKey::Nav(asset.clone());
    env.storage().persistent().set(&key, point);
    extend_persistent(env, &key);
}
