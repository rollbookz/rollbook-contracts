use soroban_sdk::contracterror;

/// Every reason the repo contract can refuse a call. The numbers are part of
/// the public interface.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum RepoError {
    // --- access and setup ---
    /// The caller is not allowed to perform this action.
    Unauthorized = 1,
    /// New business is paused by the admin.
    Paused = 2,
    /// The address is not an approved counterparty.
    CounterpartyNotApproved = 3,
    /// The cash token is not enabled.
    CashAssetNotEnabled = 4,
    /// The collateral token is not enabled.
    CollateralNotEnabled = 5,
    /// Token decimals above 18 are not supported.
    UnsupportedDecimals = 6,

    // --- master agreements ---
    /// No master agreement has this id.
    AgreementNotFound = 10,
    /// The agreement is not active (unsigned or terminated).
    AgreementNotActive = 11,
    /// The repo's parties are not the agreement's parties.
    AgreementPartyMismatch = 12,
    /// Margin deadline must be greater than zero.
    InvalidAgreementTerms = 13,

    // --- repo terms ---
    /// No repo has this id.
    RepoNotFound = 20,
    /// The seller and the buyer must be different addresses.
    SameParty = 21,
    /// A purchase price, unit count or transfer amount is zero or negative.
    InvalidAmount = 22,
    /// The haircut or margin ratio is out of range or below the asset's floor.
    InvalidMargin = 23,
    /// Term, notice or roll settings do not fit the repo kind.
    InvalidSchedule = 24,
    /// The rate is outside the allowed range.
    InvalidRate = 25,
    /// The proposal has expired.
    ProposalExpired = 26,

    // --- lifecycle ---
    /// The repo is not in the state this action needs.
    InvalidStatus = 30,
    /// The repurchase date has not been reached.
    NotMatured = 31,
    /// This repo kind does not support the action.
    WrongKind = 32,
    /// Rolling has been stopped or the roll limit reached.
    RollingStopped = 33,
    /// The collateral does not cover the purchase price after the haircut.
    InsufficientCollateral = 34,

    // --- margin ---
    /// No margin deficit above the minimum transfer amount.
    NoMarginDeficit = 40,
    /// A margin call is already outstanding.
    MarginCallOutstanding = 41,
    /// The withdrawal would leave the repo under-collateralised.
    WithdrawalTooLarge = 42,
    /// A margin call is overdue; it must be met (or acted on) first.
    MarginCallOverdue = 43,

    // --- substitution ---
    /// A substitution request is already waiting for approval.
    SubstitutionPending = 50,
    /// There is no substitution request to approve or cancel.
    NoSubstitutionPending = 51,
    /// The new collateral must be a different asset.
    SameCollateral = 52,

    // --- default ---
    /// No Event of Default the buyer can act on.
    NotInDefault = 60,
    /// Nothing is pending for the seller to claim.
    NothingToClaim = 61,

    // --- valuation ---
    /// The price adapter refused to price the collateral.
    PriceUnavailable = 70,
    /// The collateral price is quoted in a different currency from the cash.
    CurrencyMismatch = 71,
    /// An amount overflowed.
    Overflow = 72,
}
