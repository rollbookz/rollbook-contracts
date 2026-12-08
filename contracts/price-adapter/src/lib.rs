//! # Rollbook price adapter
//!
//! Gives the repo contract one validated price per collateral asset.
//!
//! Each asset is priced from Chainlink Data Feeds, from a NAV (net asset value)
//! pushed by the fund's authorised publisher, or from both. Every price passes
//! guards before it is served:
//!
//! - **Staleness:** each source has a maximum age.
//! - **Sanity:** Chainlink answers must be positive and not from the future.
//! - **Deviation:** in `ChainlinkWithNav` mode the two sources must agree
//!   within a band, and the lower value is used.
//! - **NAV step limit:** a single NAV update cannot move more than a set
//!   percentage, so a stolen publisher key cannot post an absurd value.
//! - **Circuit breaker:** the admin can freeze an asset's price.
//!
//! A failed guard returns an error. The adapter never silently falls back to
//! the other source, because a wrong collateral price is worse than none: the
//! repo contract pauses margin and close-out instead of acting on bad data.

#![no_std]

mod chainlink;
mod errors;
mod events;
mod storage;
mod types;

#[cfg(any(test, feature = "testutils"))]
pub mod testutils;

#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, Address, BytesN, ContractExecutable, Env, String};

pub use chainlink::{ProxyReadError, Round};
pub use errors::PriceError;
pub use types::*;

use chainlink::ChainlinkProxyClient;

/// A source timestamp may be at most this many seconds ahead of the ledger
/// clock (ledger close times and oracle clocks are not perfectly aligned).
const MAX_CLOCK_SKEW_SECS: u64 = 60;

const BPS: i128 = 10_000;

#[contract]
pub struct PriceAdapter;

#[contractimpl]
impl PriceAdapter {
    /// Runs once, at deployment.
    ///
    /// * `admin` - configures assets and can freeze prices.
    /// * `chainlink_proxy` - the Chainlink Data Feeds proxy for this network.
    pub fn __constructor(env: Env, admin: Address, chainlink_proxy: Address) {
        storage::set_admin(&env, &admin);
        storage::set_chainlink_proxy(&env, &chainlink_proxy);
        storage::extend_instance(&env);
    }

    // ------------------------------------------------------------------
    // Admin
    // ------------------------------------------------------------------

    /// The crate version this wasm was built from, e.g. "0.2.0". Lets
    /// integrators (and the Rollbook backend) check which code is deployed.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    pub fn admin(env: Env) -> Address {
        storage::admin(&env)
    }

    pub fn chainlink_proxy(env: Env) -> Address {
        storage::chainlink_proxy(&env)
    }

    /// Hands the admin role to `new_admin`. Both the current and the new admin
    /// must sign, so the role cannot be sent to an address nobody controls.
    pub fn set_admin(env: Env, new_admin: Address) {
        let admin = storage::admin(&env);
        admin.require_auth();
        new_admin.require_auth();
        storage::set_admin(&env, &new_admin);
        storage::extend_instance(&env);
        events::AdminChanged {
            old_admin: admin,
            new_admin,
        }
        .publish(&env);
    }

    pub fn set_chainlink_proxy(env: Env, proxy: Address) {
        storage::admin(&env).require_auth();
        storage::set_chainlink_proxy(&env, &proxy);
        storage::extend_instance(&env);
        events::ProxyChanged { proxy }.publish(&env);
    }

    /// Adds or replaces the price configuration for `asset`.
    pub fn set_asset(env: Env, asset: Address, config: AssetPriceConfig) -> Result<(), PriceError> {
        storage::admin(&env).require_auth();
        validate_config(&config)?;
        storage::set_config(&env, &asset, &config);
        storage::extend_instance(&env);
        events::AssetConfigured {
            asset,
            mode: config.mode,
            quote: config.quote,
        }
        .publish(&env);
        Ok(())
    }

    /// Deletes the configuration, freeze flag and NAV history for `asset`.
    pub fn remove_asset(env: Env, asset: Address) {
        storage::admin(&env).require_auth();
        storage::remove_config(&env, &asset);
        events::AssetRemoved { asset }.publish(&env);
    }

    /// Circuit breaker. While frozen, `price` fails for this asset, which
    /// halts margin calls, rolls and close-outs that depend on it.
    pub fn set_frozen(env: Env, asset: Address, frozen: bool) -> Result<(), PriceError> {
        storage::admin(&env).require_auth();
        if storage::config(&env, &asset).is_none() {
            return Err(PriceError::NotConfigured);
        }
        storage::set_frozen(&env, &asset, frozen);
        events::AssetFrozen { asset, frozen }.publish(&env);
        Ok(())
    }

    pub fn asset_config(env: Env, asset: Address) -> Option<AssetPriceConfig> {
        storage::config(&env, &asset)
    }

    pub fn is_frozen(env: Env, asset: Address) -> bool {
        storage::is_frozen(&env, &asset)
    }

    /// Replaces the contract code (testnet iteration and bug fixes).
    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        storage::admin(&env).require_auth();
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }

    // ------------------------------------------------------------------
    // NAV publishing
    // ------------------------------------------------------------------

    /// Publishes a NAV for `asset`. Only the asset's configured publisher can
    /// call this.
    ///
    /// * `value` - NAV per whole token in the quote currency, 18 decimals.
    /// * `as_of` - the valuation time this NAV refers to (Unix seconds).
    pub fn publish_nav(
        env: Env,
        asset: Address,
        value: i128,
        as_of: u64,
    ) -> Result<(), PriceError> {
        let config = storage::config(&env, &asset).ok_or(PriceError::NotConfigured)?;
        let publisher = config.nav_publisher.clone().ok_or(PriceError::NavNotUsed)?;
        publisher.require_auth();

        let previous = storage::nav(&env, &asset);
        check_new_nav(&env, &config, previous.as_ref(), value, as_of, true)?;
        write_nav(&env, &asset, value, as_of, false);
        Ok(())
    }

    /// Admin escape hatch for a legitimate NAV move larger than
    /// `max_nav_move_bps` (or to correct a bad value). Still requires a
    /// positive value and an `as_of` that is not in the future.
    pub fn override_nav(
        env: Env,
        asset: Address,
        value: i128,
        as_of: u64,
    ) -> Result<(), PriceError> {
        storage::admin(&env).require_auth();
        let config = storage::config(&env, &asset).ok_or(PriceError::NotConfigured)?;
        if config.nav_publisher.is_none() {
            return Err(PriceError::NavNotUsed);
        }
        check_new_nav(&env, &config, None, value, as_of, false)?;
        write_nav(&env, &asset, value, as_of, true);
        Ok(())
    }

    pub fn nav(env: Env, asset: Address) -> Option<NavPoint> {
        storage::nav(&env, &asset)
    }

    // ------------------------------------------------------------------
    // Reading prices
    // ------------------------------------------------------------------

    /// Returns the validated price for `asset`, or the first guard that failed.
    pub fn price(env: Env, asset: Address) -> Result<Price, PriceError> {
        evaluate(&env, &asset).price
    }

    /// Like `price`, but never fails: returns each source's raw reading, the
    /// price that would be served, and the error code if it would be refused.
    pub fn check(env: Env, asset: Address) -> PriceCheck {
        let evaluation = evaluate(&env, &asset);
        let empty = SourceReading {
            value: 0,
            timestamp: 0,
        };
        let (price, timestamp, error_code) = match evaluation.price {
            Ok(price) => (price.value, price.timestamp, 0),
            Err(error) => (0, 0, error as u32),
        };
        PriceCheck {
            feed: evaluation.feed.unwrap_or(empty.clone()),
            nav: evaluation.nav.unwrap_or(empty),
            price,
            timestamp,
            error_code,
        }
    }
}

// ----------------------------------------------------------------------
// Internal helpers (not callable from outside the contract)
// ----------------------------------------------------------------------

/// Checks that a configuration has what its mode needs.
fn validate_config(config: &AssetPriceConfig) -> Result<(), PriceError> {
    let uses_feed = matches!(
        config.mode,
        PriceMode::Chainlink | PriceMode::ChainlinkWithNav
    );
    let uses_nav = matches!(config.mode, PriceMode::Nav | PriceMode::ChainlinkWithNav);

    if uses_feed && (config.feed_id.is_none() || config.max_feed_age == 0) {
        return Err(PriceError::InvalidConfig);
    }
    if uses_nav && (config.nav_publisher.is_none() || config.max_nav_age == 0) {
        return Err(PriceError::InvalidConfig);
    }
    // A NAV publisher on a Chainlink-only asset would be ignored; refuse it so
    // the configuration says what it does.
    if !uses_nav && config.nav_publisher.is_some() {
        return Err(PriceError::InvalidConfig);
    }
    if config.mode == PriceMode::ChainlinkWithNav
        && (config.max_deviation_bps == 0 || config.max_deviation_bps >= BPS as u32)
    {
        return Err(PriceError::InvalidConfig);
    }
    if config.max_nav_move_bps >= BPS as u32 {
        return Err(PriceError::InvalidConfig);
    }
    Ok(())
}

/// Validates a NAV before it is stored.
fn check_new_nav(
    env: &Env,
    config: &AssetPriceConfig,
    previous: Option<&NavPoint>,
    value: i128,
    as_of: u64,
    enforce_move_limit: bool,
) -> Result<(), PriceError> {
    if value <= 0 {
        return Err(PriceError::NavNonPositive);
    }
    let now = env.ledger().timestamp();
    if as_of > now + MAX_CLOCK_SKEW_SECS {
        return Err(PriceError::NavFromFuture);
    }
    if let Some(previous) = previous {
        if as_of <= previous.as_of {
            return Err(PriceError::NavOutOfOrder);
        }
        if enforce_move_limit && config.max_nav_move_bps > 0 {
            let moved = (value - previous.value).abs();
            // moved / previous > limit / 10_000, rearranged to avoid division.
            if moved * BPS > (config.max_nav_move_bps as i128) * previous.value {
                return Err(PriceError::NavMoveTooLarge);
            }
        }
    }
    Ok(())
}

fn write_nav(env: &Env, asset: &Address, value: i128, as_of: u64, by_admin: bool) {
    let point = NavPoint {
        value,
        as_of,
        published_at: env.ledger().timestamp(),
    };
    storage::set_nav(env, asset, &point);
    events::NavPublished {
        asset: asset.clone(),
        value,
        as_of,
        by_admin,
    }
    .publish(env);
}

/// What `evaluate` found: the raw readings plus the final verdict.
struct Evaluation {
    feed: Option<SourceReading>,
    nav: Option<SourceReading>,
    price: Result<Price, PriceError>,
}

impl Evaluation {
    fn failed(error: PriceError) -> Self {
        Evaluation {
            feed: None,
            nav: None,
            price: Err(error),
        }
    }
}

/// Reads the sources an asset's mode needs and applies every guard.
fn evaluate(env: &Env, asset: &Address) -> Evaluation {
    let config = match storage::config(env, asset) {
        Some(config) => config,
        None => return Evaluation::failed(PriceError::NotConfigured),
    };
    let now = env.ledger().timestamp();

    let uses_feed = matches!(
        config.mode,
        PriceMode::Chainlink | PriceMode::ChainlinkWithNav
    );
    let uses_nav = matches!(config.mode, PriceMode::Nav | PriceMode::ChainlinkWithNav);

    // 1. Collect raw readings.
    let feed_reading = if uses_feed {
        Some(read_feed(env, config.feed_id.as_ref().unwrap()))
    } else {
        None
    };
    let nav_reading = if uses_nav {
        Some(
            storage::nav(env, asset)
                .map(|point| SourceReading {
                    value: point.value,
                    timestamp: point.as_of,
                })
                .ok_or(PriceError::NavMissing),
        )
    } else {
        None
    };

    let feed = feed_reading.clone().and_then(|r| r.ok());
    let nav = nav_reading.clone().and_then(|r| r.ok());

    // 2. Apply the guards, in a fixed order so the reported error is stable.
    let verdict = (|| -> Result<Price, PriceError> {
        if storage::is_frozen(env, asset) {
            return Err(PriceError::AssetFrozen);
        }
        if let Some(reading) = feed_reading {
            let reading = reading?;
            check_fresh(
                now,
                reading.timestamp,
                config.max_feed_age,
                PriceError::FeedStale,
                PriceError::FeedFromFuture,
            )?;
        }
        if let Some(reading) = nav_reading {
            let reading = reading?;
            check_fresh(
                now,
                reading.timestamp,
                config.max_nav_age,
                PriceError::NavStale,
                PriceError::NavFromFuture,
            )?;
        }

        let (value, timestamp) = match config.mode {
            PriceMode::Chainlink => {
                let f = feed.clone().unwrap();
                (f.value, f.timestamp)
            }
            PriceMode::Nav => {
                let n = nav.clone().unwrap();
                (n.value, n.timestamp)
            }
            PriceMode::ChainlinkWithNav => {
                let f = feed.clone().unwrap();
                let n = nav.clone().unwrap();
                let low = core::cmp::min(f.value, n.value);
                let gap = (f.value - n.value).abs();
                if gap * BPS > (config.max_deviation_bps as i128) * low {
                    return Err(PriceError::DeviationTooHigh);
                }
                (low, core::cmp::min(f.timestamp, n.timestamp))
            }
        };

        Ok(Price {
            value,
            decimals: PRICE_DECIMALS,
            quote: config.quote.clone(),
            timestamp,
        })
    })();

    Evaluation {
        feed,
        nav,
        price: verdict,
    }
}

/// Calls the Chainlink proxy and checks the answer is a positive i128.
fn read_feed(env: &Env, feed_id: &BytesN<32>) -> Result<SourceReading, PriceError> {
    let proxy = storage::chainlink_proxy(env);
    let client = ChainlinkProxyClient::new(env, &proxy);

    // `try_` variants return an error instead of aborting the whole
    // transaction when the called contract fails.
    let round = match client.try_latest_round(feed_id, &PRICE_DECIMALS) {
        Ok(Ok(round)) => round,
        _ => return Err(PriceError::FeedUnavailable),
    };
    let value = round.answer.to_i128().ok_or(PriceError::FeedOutOfRange)?;
    if value <= 0 {
        return Err(PriceError::FeedNonPositive);
    }
    Ok(SourceReading {
        value,
        timestamp: round.timestamp,
    })
}

fn check_fresh(
    now: u64,
    observed_at: u64,
    max_age: u64,
    stale: PriceError,
    from_future: PriceError,
) -> Result<(), PriceError> {
    if observed_at > now + MAX_CLOCK_SKEW_SECS {
        return Err(from_future);
    }
    if now > observed_at && now - observed_at > max_age {
        return Err(stale);
    }
    Ok(())
}
