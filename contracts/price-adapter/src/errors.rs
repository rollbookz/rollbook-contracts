use soroban_sdk::contracterror;

/// Every reason the adapter can refuse a request. The numbers are part of the
/// public interface: off-chain services map them to messages.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum PriceError {
    /// No configuration exists for this asset.
    NotConfigured = 1,
    /// The admin has frozen this asset's price (circuit breaker).
    AssetFrozen = 2,
    /// The configuration is missing a field its mode needs, or has a bad value.
    InvalidConfig = 3,
    /// The Chainlink proxy call failed (no data, feed frozen, bad decimals...).
    FeedUnavailable = 4,
    /// Chainlink returned zero or a negative answer.
    FeedNonPositive = 5,
    /// Chainlink's answer does not fit in an i128 at 18 decimals.
    FeedOutOfRange = 6,
    /// Chainlink's observation is older than `max_feed_age`.
    FeedStale = 7,
    /// Chainlink's observation time is ahead of the ledger clock.
    FeedFromFuture = 8,
    /// No NAV has been published for this asset yet.
    NavMissing = 9,
    /// The latest NAV is older than `max_nav_age`.
    NavStale = 10,
    /// Chainlink and NAV disagree by more than `max_deviation_bps`.
    DeviationTooHigh = 11,
    /// A published NAV must be greater than zero.
    NavNonPositive = 12,
    /// A NAV's `as_of` must be later than the previous one's.
    NavOutOfOrder = 13,
    /// A NAV's `as_of` is ahead of the ledger clock.
    NavFromFuture = 14,
    /// The NAV moved more than `max_nav_move_bps` since the previous value.
    NavMoveTooLarge = 15,
    /// This asset's mode does not use a NAV publisher.
    NavNotUsed = 16,
}
