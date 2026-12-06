//! Data types for master agreements, repos, margin and close-out.
//!
//! Terms follow the GMRA 2011 and the SIFMA MRA (1996). In a repo the
//! **seller** sells securities (collateral) for cash and agrees to buy
//! equivalent securities back later; the **buyer** is the cash provider.

use soroban_sdk::{contracttype, Address, BytesN, String, Symbol};

// ----------------------------------------------------------------------
// Master agreements (the off-chain legal contract, anchored by hash)
// ----------------------------------------------------------------------

/// Which industry master agreement governs the trades.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgreementKind {
    /// ICMA/SIFMA Global Master Repurchase Agreement, 2011 version.
    Gmra2011,
    /// SIFMA Master Repurchase Agreement, September 1996 version.
    Mra1996,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgreementStatus {
    /// Proposed by one party, waiting for the other to sign.
    Proposed,
    /// Signed by both parties; repos can be traded under it.
    Active,
    /// Closed to new repos. Repos already open run to completion.
    Terminated,
}

/// The economic terms both parties sign up to, mirroring Annex I elections.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgreementTerms {
    pub kind: AgreementKind,
    /// SHA-256 of the executed agreement document (PDF), so either party can
    /// prove which text they signed. The document itself stays off chain.
    pub document_hash: BytesN<32>,
    /// Time the seller has to meet a margin call, in seconds (the GMRA Annex I
    /// "minimum period", or the MRA margin notice rule).
    pub margin_deadline_secs: u64,
    /// Settlement grace after the repurchase date before a failure to
    /// repurchase becomes an Event of Default the buyer can act on.
    pub repurchase_grace_secs: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MasterAgreement {
    pub id: u64,
    /// The party that proposed the agreement.
    pub party_a: Address,
    /// The party that must countersign.
    pub party_b: Address,
    pub terms: AgreementTerms,
    pub status: AgreementStatus,
    pub proposed_at: u64,
    pub signed_at: u64,
}

// ----------------------------------------------------------------------
// Allowlists
// ----------------------------------------------------------------------

/// An approved counterparty (set by the venue/operator admin).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Counterparty {
    pub name: String,
    /// Legal Entity Identifier, if the entity has one (empty otherwise).
    pub lei: String,
    pub approved: bool,
    pub updated_at: u64,
}

/// A token accepted as the cash leg.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CashAsset {
    /// Currency the token represents, e.g. `USD`. Collateral prices must be
    /// quoted in this currency.
    pub currency: Symbol,
    pub decimals: u32,
    pub enabled: bool,
}

/// A token accepted as collateral.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollateralAsset {
    pub decimals: u32,
    /// The smallest haircut any repo may use for this asset, in basis points.
    pub min_haircut_bps: u32,
    pub enabled: bool,
}

// ----------------------------------------------------------------------
// Repos
// ----------------------------------------------------------------------

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepoKind {
    /// Fixed term: the repurchase date is set at the start.
    Fixed,
    /// Open ("terminable on demand"): runs until either party demands
    /// termination with notice.
    Open,
    /// Auto-rolling: at the end of each term it rolls into a new term, with
    /// the accrued price differential capitalised, until either party stops it.
    Rolling,
}

/// Day-count basis for the price differential.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DayCount {
    /// Actual/360: USD and EUR money-market convention (and the MRA default).
    Act360,
    /// Actual/365: GBP convention.
    Act365,
}

/// How transaction exposure is computed (GMRA 2011, definition of
/// "Transaction Exposure", options (A) and (B) in Annex I).
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarginMethod {
    /// (A) E = R x MR - MV. `margin_bps` is the margin ratio, e.g. 10200 =
    /// 102%. The MRA's "Buyer's Margin Percentage" works the same way.
    MarginRatio,
    /// (B) E = R - MV x (1 - H). `margin_bps` is the haircut H, e.g. 200 = 2%.
    Haircut,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepoStatus {
    /// Proposed; the proposer's leg is held in escrow.
    Proposed,
    /// Both legs settled; collateral held by this contract for the buyer.
    Active,
    /// Repurchased: cash returned to the buyer, collateral to the seller.
    Closed,
    /// Proposal withdrawn before acceptance; escrow refunded.
    Cancelled,
    /// Closed out after an Event of Default.
    Defaulted,
}

/// What a proposer submits. Amounts are in each token's smallest unit.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoTerms {
    pub agreement_id: u64,
    pub seller: Address,
    pub buyer: Address,
    pub kind: RepoKind,
    pub cash_asset: Address,
    /// Cash paid by the buyer to the seller at the start.
    pub purchase_price: i128,
    /// Annual pricing rate in basis points. May be negative.
    pub rate_bps: i32,
    pub day_count: DayCount,
    pub collateral_asset: Address,
    pub collateral_units: i128,
    pub margin_method: MarginMethod,
    /// Haircut (method B) or margin ratio (method A), in basis points.
    pub margin_bps: u32,
    /// Minimum transfer amount in cash units: smaller deficits do not trigger
    /// a margin call.
    pub min_transfer: i128,
    /// Fixed: length of the repo. Rolling: length of each term. Open: 0.
    pub term_secs: u64,
    /// Open: notice a party must give when demanding termination.
    pub notice_secs: u64,
    /// Rolling: stop after this many rolls (0 = no limit).
    pub max_rolls: u32,
    /// Fixed and Rolling: may the seller repurchase before the repurchase date?
    pub early_termination: bool,
    /// SHA-256 of the trade confirmation (GMRA para 3(b)).
    pub confirmation_hash: BytesN<32>,
    /// The proposal lapses if not accepted by this time (Unix seconds).
    pub expires_at: u64,
}

/// A repo transaction and its live state.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Repo {
    pub id: u64,
    pub agreement_id: u64,
    pub seller: Address,
    pub buyer: Address,
    pub proposer: Address,
    pub kind: RepoKind,
    pub status: RepoStatus,
    pub cash_asset: Address,
    /// Current purchase price. Starts as the agreed purchase price and grows
    /// by the capitalised price differential at each roll.
    pub principal: i128,
    pub rate_bps: i32,
    pub day_count: DayCount,
    pub collateral_asset: Address,
    /// Collateral held for this repo (purchased securities plus any margin
    /// securities, which are always the same asset).
    pub collateral_units: i128,
    /// Cash margin posted by the seller and held by this contract.
    pub cash_margin: i128,
    pub margin_method: MarginMethod,
    pub margin_bps: u32,
    pub min_transfer: i128,
    pub term_secs: u64,
    pub notice_secs: u64,
    pub max_rolls: u32,
    pub early_termination: bool,
    pub confirmation_hash: BytesN<32>,
    pub expires_at: u64,
    pub created_at: u64,
    /// Purchase date (when both legs settled). 0 while proposed.
    pub opened_at: u64,
    /// Start of the current accrual period (resets at each roll).
    pub accrual_start: u64,
    /// Repurchase date. 0 for an open repo with no termination demanded.
    pub maturity: u64,
    pub roll_count: u32,
    pub rolling_stopped: bool,
    pub closed_at: u64,
}

// ----------------------------------------------------------------------
// Margin, substitution and default
// ----------------------------------------------------------------------

/// An outstanding margin call on the seller.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarginCall {
    /// Exposure when the call was made, in cash units.
    pub amount: i128,
    /// Value delivered against the call so far, in cash units.
    pub covered: i128,
    pub issued_at: u64,
    pub deadline: u64,
    pub issued_by: Address,
}

/// New collateral the seller has escrowed while waiting for the buyer to
/// agree to a substitution.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingSubstitution {
    pub new_asset: Address,
    pub new_units: i128,
    pub new_margin_bps: u32,
    pub requested_at: u64,
}

/// A live valuation of a repo.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Exposure {
    /// Repurchase price now: principal plus accrued price differential.
    pub repurchase_price: i128,
    /// Collateral price per whole token, 18 decimals.
    pub price: i128,
    pub price_timestamp: u64,
    /// Market value of the collateral, in cash units.
    pub market_value: i128,
    /// Market value after the haircut or margin ratio, in cash units: the
    /// amount of repurchase price the collateral is treated as covering.
    pub adjusted_value: i128,
    pub cash_margin: i128,
    /// Positive: the buyer is under-collateralised by this much (margin
    /// deficit). Negative: the seller has this much excess margin.
    pub exposure: i128,
    /// Collateral units the seller must add to clear a deficit (0 if none).
    pub units_to_cure: i128,
}

/// The on-chain Events of Default the buyer can act on.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefaultReason {
    /// Nothing the buyer can act on right now.
    None,
    /// The seller did not repurchase by the repurchase date plus grace
    /// (GMRA para 10(a)(i)).
    RepurchaseFailure,
    /// The seller did not meet a margin call by its deadline
    /// (GMRA para 10(a)(iv)).
    MarginFailure,
}

/// The result of a close-out after an Event of Default.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloseOut {
    pub reason: DefaultReason,
    pub declared_at: u64,
    pub repurchase_price: i128,
    /// Price used to value the collateral (18 decimals).
    pub price: i128,
    /// Cash margin applied to the repurchase price and paid to the buyer.
    pub cash_applied: i128,
    /// Cash margin left over and returned to the seller.
    pub cash_returned: i128,
    /// Collateral delivered to the buyer to cover what remained owed.
    pub units_to_buyer: i128,
    /// Collateral left over and returned to the seller.
    pub units_to_seller: i128,
    /// What remains owed to the buyer after all collateral is applied, in cash
    /// units: an unsecured claim under the master agreement.
    pub shortfall: i128,
    /// Collateral owed to the seller that could not be delivered (for example
    /// because the token issuer froze the seller). Claimable later.
    pub seller_units_pending: i128,
    pub seller_cash_pending: i128,
}

/// Contract-wide settings.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub admin: Address,
    pub price_adapter: Address,
    pub keeper: Address,
    pub paused: bool,
}
