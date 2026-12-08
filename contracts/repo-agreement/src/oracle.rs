//! Client for the Rollbook price adapter.
//!
//! Only the `price` function is needed here. The `Price` struct must match the
//! adapter's field names and types exactly, because values cross the contract
//! boundary as maps keyed by field name.

use soroban_sdk::{contractclient, contracttype, Address, Env, Symbol};

use crate::errors::RepoError;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Price {
    pub value: i128,
    pub decimals: u32,
    pub quote: Symbol,
    pub timestamp: u64,
}

#[allow(dead_code)]
#[contractclient(name = "PriceAdapterClient")]
pub trait PriceAdapterInterface {
    fn price(env: Env, asset: Address) -> Price;
}

/// Fetches a price and checks it is usable against cash in `currency`.
///
/// Any refusal by the adapter (stale, deviating, frozen, unconfigured)
/// becomes `PriceUnavailable`, so the calling action stops instead of using a
/// bad price.
pub fn fetch(
    env: &Env,
    adapter: &Address,
    asset: &Address,
    currency: &Symbol,
) -> Result<Price, RepoError> {
    let client = PriceAdapterClient::new(env, adapter);
    let price = match client.try_price(asset) {
        Ok(Ok(price)) => price,
        _ => return Err(RepoError::PriceUnavailable),
    };
    if price.value <= 0 || price.decimals != crate::math::PRICE_DECIMALS {
        return Err(RepoError::PriceUnavailable);
    }
    if &price.quote != currency {
        return Err(RepoError::CurrencyMismatch);
    }
    Ok(price)
}
