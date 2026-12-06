//! Data types stored by, passed to, and returned from the price adapter.

use soroban_sdk::{contracttype, Address, BytesN, Symbol};

/// Every price the adapter returns uses 18 decimal places, the same precision
/// Chainlink Data Feeds on Stellar store their answers at.
/// So a price of 1.00 is `1_000_000_000_000_000_000`.
pub const PRICE_DECIMALS: u32 = 18;

/// How the adapter turns its sources into one price for an asset.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PriceMode {
    /// Use only the Chainlink Data Feeds proxy.
    Chainlink,
    /// Use only the net asset value (NAV) pushed by the fund's authorised publisher
    /// (typically the fund administrator or transfer agent).
    Nav,
    /// Read both sources. Both must be fresh and must agree within
    /// `max_deviation_bps`; the lower of the two is used, which is the
    /// conservative choice when valuing collateral.
    ChainlinkWithNav,
}

/// Per-asset configuration, set by the adapter admin.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetPriceConfig {
    pub mode: PriceMode,
    /// The currency the price is quoted in, for example `USD`.
    /// The repo contract refuses to value collateral against cash in a
    /// different currency.
    pub quote: Symbol,
    /// Chainlink `data_id` (the Feed ID). Required for `Chainlink` and
    /// `ChainlinkWithNav`.
    pub feed_id: Option<BytesN<32>>,
    /// The only address allowed to publish NAV for this asset. Required for
    /// `Nav` and `ChainlinkWithNav`.
    pub nav_publisher: Option<Address>,
    /// Oldest acceptable Chainlink observation, in seconds. Chainlink feeds on
    /// Stellar update on a deviation threshold or a heartbeat (about 24 hours on
    /// the current feeds), so this should be at least the feed heartbeat.
    pub max_feed_age: u64,
    /// Oldest acceptable NAV, in seconds (for example 26 hours for a daily NAV).
    pub max_nav_age: u64,
    /// Largest allowed gap between Chainlink and NAV, in basis points of the
    /// lower value. Used by `ChainlinkWithNav` only.
    pub max_deviation_bps: u32,
    /// Largest allowed move between one published NAV and the next, in basis
    /// points. Stops a compromised publisher key from posting an absurd value.
    /// Zero disables the check. The admin can still post a larger move with
    /// `override_nav`.
    pub max_nav_move_bps: u32,
}

/// One NAV observation.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NavPoint {
    /// NAV per whole token, in the quote currency, with 18 decimals.
    pub value: i128,
    /// The valuation time the NAV refers to (Unix seconds).
    pub as_of: u64,
    /// The ledger time the NAV was written on chain (Unix seconds).
    pub published_at: u64,
}

/// A validated price.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Price {
    /// Price of one whole token in `quote`, with `decimals` decimals.
    pub value: i128,
    pub decimals: u32,
    pub quote: Symbol,
    /// Observation time of the oldest source used (Unix seconds).
    pub timestamp: u64,
}

/// A raw reading from one source, before the guards are applied.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceReading {
    pub value: i128,
    pub timestamp: u64,
}

/// Diagnostic view returned by `check`: what each source said and whether a
/// price would be served. Never fails, so dashboards and keepers can show why
/// a price is refused.
///
/// Valid readings and prices are always positive, so a zero value means
/// "not used or not available".
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceCheck {
    pub feed: SourceReading,
    pub nav: SourceReading,
    /// The price `price` would return, or 0 if it would be refused.
    pub price: i128,
    pub timestamp: u64,
    /// 0 when a price would be served, otherwise the `PriceError` code.
    pub error_code: u32,
}
