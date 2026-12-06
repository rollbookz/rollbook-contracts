//! Events published by the repo contract.
//!
//! The first topic is the event name in snake_case (for example
//! `repo_opened`) and the second is usually the agreement or repo id. The
//! Rollbook backend indexes these to build positions, notices and webhooks.

use soroban_sdk::{contractevent, Address, BytesN, Symbol};

use crate::types::{AgreementKind, DefaultReason, RepoKind};

// --- administration ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigUpdated {
    pub admin: Address,
    pub price_adapter: Address,
    pub keeper: Address,
    pub paused: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterpartyUpdated {
    #[topic]
    pub account: Address,
    pub approved: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CashAssetUpdated {
    #[topic]
    pub token: Address,
    pub currency: Symbol,
    pub enabled: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollateralAssetUpdated {
    #[topic]
    pub token: Address,
    pub min_haircut_bps: u32,
    pub enabled: bool,
}

// --- master agreements ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgreementProposed {
    #[topic]
    pub id: u64,
    pub party_a: Address,
    pub party_b: Address,
    pub kind: AgreementKind,
    pub document_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgreementSigned {
    #[topic]
    pub id: u64,
    pub signed_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgreementTerminated {
    #[topic]
    pub id: u64,
    pub by: Address,
}

// --- repo lifecycle ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoProposed {
    #[topic]
    pub id: u64,
    pub agreement_id: u64,
    pub proposer: Address,
    pub seller: Address,
    pub buyer: Address,
    pub kind: RepoKind,
    pub purchase_price: i128,
    pub collateral_units: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoCancelled {
    #[topic]
    pub id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoOpened {
    #[topic]
    pub id: u64,
    pub purchase_price: i128,
    pub collateral_units: i128,
    pub maturity: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoRepurchased {
    #[topic]
    pub id: u64,
    pub repurchase_price: i128,
    pub cash_margin_applied: i128,
    pub collateral_units: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoRolled {
    #[topic]
    pub id: u64,
    pub roll_count: u32,
    pub capitalised: i128,
    pub principal: i128,
    pub maturity: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingStopped {
    #[topic]
    pub id: u64,
    pub by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerminationDemanded {
    #[topic]
    pub id: u64,
    pub by: Address,
    pub termination_date: u64,
}

// --- margin ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarginCallIssued {
    #[topic]
    pub id: u64,
    pub amount: i128,
    pub deadline: u64,
    pub issued_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarginPosted {
    #[topic]
    pub id: u64,
    pub units: i128,
    pub cash: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarginCallMet {
    #[topic]
    pub id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExcessWithdrawn {
    #[topic]
    pub id: u64,
    pub units: i128,
    pub cash: i128,
}

// --- substitution ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubstitutionRequested {
    #[topic]
    pub id: u64,
    pub new_asset: Address,
    pub new_units: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubstitutionApproved {
    #[topic]
    pub id: u64,
    pub old_asset: Address,
    pub old_units: i128,
    pub new_asset: Address,
    pub new_units: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubstitutionCancelled {
    #[topic]
    pub id: u64,
    pub by: Address,
}

// --- default ---

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultClosedOut {
    #[topic]
    pub id: u64,
    pub reason: DefaultReason,
    pub repurchase_price: i128,
    pub price: i128,
    pub cash_applied: i128,
    pub units_to_buyer: i128,
    pub units_to_seller: i128,
    pub shortfall: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloseOutClaimed {
    #[topic]
    pub id: u64,
    pub units: i128,
    pub cash: i128,
}
