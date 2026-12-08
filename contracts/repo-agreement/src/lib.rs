//! # Rollbook repo agreement
//!
//! A repo (repurchase agreement) is a short-term loan of cash against
//! securities: the **seller** sells collateral to the **buyer** for cash (the
//! purchase price) and agrees to buy equivalent collateral back later for the
//! purchase price plus interest (the repurchase price).
//!
//! This contract runs the whole lifecycle for repos between approved
//! counterparties, under a master agreement (GMRA 2011 or MRA 1996) whose
//! document hash both parties sign on chain:
//!
//! 1. **Propose:** one party submits the terms and escrows its own leg (the
//!    seller its collateral, or the buyer its cash).
//! 2. **Accept:** the other party accepts. Both legs settle in the same
//!    transaction (delivery versus payment). Collateral is then held by this
//!    contract as settlement agent for the buyer, so the return leg and any
//!    close-out can be enforced on chain.
//! 3. **Live:** interest accrues; margin calls, cash and securities margin,
//!    excess withdrawal, substitution, termination demands and rolls.
//! 4. **Close:** the seller pays the repurchase price and gets the collateral
//!    back in one transaction, or, after an Event of Default, the buyer closes
//!    out against the collateral at the oracle price.
//!
//! All token movements use the standard token interface, so the contract
//! works with Stellar Asset Contract (SAC) tokens and with OpenZeppelin
//! `stellar-contracts` RWA tokens. An RWA token checks the identity of both
//! sides of every transfer, so the token issuer must register this contract
//! as a verified holder before it can hold that token as collateral.

#![no_std]

mod errors;
mod events;
mod math;
mod oracle;
mod storage;
mod types;

#[cfg(test)]
mod test;

use soroban_sdk::{
    contract, contractimpl, token::TokenClient, Address, BytesN, ContractExecutable, Env, String,
    Symbol,
};

pub use errors::RepoError;
pub use types::*;

use storage::DataKey;

/// Pricing rates are limited to +/-1000% a year.
const MAX_RATE_BPS: i64 = 100_000;

#[contract]
pub struct RepoAgreement;

#[contractimpl]
impl RepoAgreement {
    /// Runs once, at deployment.
    ///
    /// * `admin` - the operator: approves counterparties and assets.
    /// * `price_adapter` - the Rollbook price adapter contract.
    /// * `keeper` - the account allowed to roll repos and issue margin calls
    ///   automatically (in addition to the parties themselves).
    pub fn __constructor(env: Env, admin: Address, price_adapter: Address, keeper: Address) {
        storage::set_config(
            &env,
            &Config {
                admin,
                price_adapter,
                keeper,
                paused: false,
            },
        );
    }

    // ==================================================================
    // Administration
    // ==================================================================

    /// The crate version this wasm was built from, e.g. "0.2.0". Lets
    /// integrators (and the Rollbook backend) check which code is deployed.
    pub fn version(env: Env) -> String {
        String::from_str(&env, env!("CARGO_PKG_VERSION"))
    }

    pub fn config(env: Env) -> Config {
        storage::config(&env)
    }

    /// Hands the admin role to `new_admin`. Both must sign.
    pub fn set_admin(env: Env, new_admin: Address) {
        let mut config = require_admin(&env);
        new_admin.require_auth();
        config.admin = new_admin;
        save_config(&env, &config);
    }

    pub fn set_price_adapter(env: Env, price_adapter: Address) {
        let mut config = require_admin(&env);
        config.price_adapter = price_adapter;
        save_config(&env, &config);
    }

    pub fn set_keeper(env: Env, keeper: Address) {
        let mut config = require_admin(&env);
        config.keeper = keeper;
        save_config(&env, &config);
    }

    /// Pauses new business: proposals, acceptances and rolls. Repurchases,
    /// margin, substitution and close-outs keep working so open positions can
    /// always be managed and unwound.
    pub fn set_paused(env: Env, paused: bool) {
        let mut config = require_admin(&env);
        config.paused = paused;
        save_config(&env, &config);
    }

    /// Approves (or revokes) a counterparty. Revoking blocks new agreements
    /// and repos but does not affect repos already open.
    pub fn set_counterparty(env: Env, account: Address, name: String, lei: String, approved: bool) {
        require_admin(&env);
        let info = Counterparty {
            name,
            lei,
            approved,
            updated_at: env.ledger().timestamp(),
        };
        storage::set_counterparty(&env, &account, &info);
        events::CounterpartyUpdated { account, approved }.publish(&env);
    }

    /// Enables (or disables) a token as the cash leg. `currency` is what the
    /// token represents (e.g. `USD`); collateral prices must use the same.
    pub fn set_cash_asset(
        env: Env,
        token: Address,
        currency: Symbol,
        enabled: bool,
    ) -> Result<(), RepoError> {
        require_admin(&env);
        let decimals = TokenClient::new(&env, &token).decimals();
        if decimals > 18 {
            return Err(RepoError::UnsupportedDecimals);
        }
        let info = CashAsset {
            currency: currency.clone(),
            decimals,
            enabled,
        };
        storage::set_cash_asset(&env, &token, &info);
        events::CashAssetUpdated {
            token,
            currency,
            enabled,
        }
        .publish(&env);
        Ok(())
    }

    /// Enables (or disables) a token as collateral, with the smallest haircut
    /// any repo may apply to it. The token also needs a price configuration in
    /// the price adapter.
    pub fn set_collateral_asset(
        env: Env,
        token: Address,
        min_haircut_bps: u32,
        enabled: bool,
    ) -> Result<(), RepoError> {
        require_admin(&env);
        if min_haircut_bps as i128 >= math::BPS {
            return Err(RepoError::InvalidMargin);
        }
        let decimals = TokenClient::new(&env, &token).decimals();
        if decimals > 18 {
            return Err(RepoError::UnsupportedDecimals);
        }
        let info = CollateralAsset {
            decimals,
            min_haircut_bps,
            enabled,
        };
        storage::set_collateral_asset(&env, &token, &info);
        events::CollateralAssetUpdated {
            token,
            min_haircut_bps,
            enabled,
        }
        .publish(&env);
        Ok(())
    }

    pub fn counterparty(env: Env, account: Address) -> Option<Counterparty> {
        storage::counterparty(&env, &account)
    }

    pub fn cash_asset(env: Env, token: Address) -> Option<CashAsset> {
        storage::cash_asset(&env, &token)
    }

    pub fn collateral_asset(env: Env, token: Address) -> Option<CollateralAsset> {
        storage::collateral_asset(&env, &token)
    }

    /// Replaces the contract code.
    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>) {
        require_admin(&env);
        env.deployer()
            .update_current_contract(ContractExecutable::Wasm(new_wasm_hash));
    }

    // ==================================================================
    // Master agreements
    // ==================================================================

    /// Proposes a master agreement to `counterparty`. Returns its id.
    ///
    /// `terms.document_hash` is the SHA-256 of the executed GMRA or MRA
    /// document. Repos can only be traded once the counterparty signs.
    pub fn propose_agreement(
        env: Env,
        proposer: Address,
        counterparty: Address,
        terms: AgreementTerms,
    ) -> Result<u64, RepoError> {
        proposer.require_auth();
        if proposer == counterparty {
            return Err(RepoError::SameParty);
        }
        storage::require_approved(&env, &proposer)?;
        storage::require_approved(&env, &counterparty)?;
        if terms.margin_deadline_secs == 0 {
            return Err(RepoError::InvalidAgreementTerms);
        }

        let id = storage::next_id(&env, DataKey::NextAgreementId);
        let agreement = MasterAgreement {
            id,
            party_a: proposer.clone(),
            party_b: counterparty.clone(),
            terms: terms.clone(),
            status: AgreementStatus::Proposed,
            proposed_at: env.ledger().timestamp(),
            signed_at: 0,
        };
        storage::set_agreement(&env, &agreement);
        storage::extend_instance(&env);

        events::AgreementProposed {
            id,
            party_a: proposer,
            party_b: counterparty,
            kind: terms.kind,
            document_hash: terms.document_hash,
        }
        .publish(&env);
        Ok(id)
    }

    /// The counterparty signs (accepts) a proposed agreement.
    pub fn sign_agreement(env: Env, signer: Address, id: u64) -> Result<(), RepoError> {
        signer.require_auth();
        let mut agreement = storage::agreement(&env, id)?;
        if agreement.status != AgreementStatus::Proposed {
            return Err(RepoError::InvalidStatus);
        }
        if signer != agreement.party_b {
            return Err(RepoError::Unauthorized);
        }
        storage::require_approved(&env, &signer)?;

        agreement.status = AgreementStatus::Active;
        agreement.signed_at = env.ledger().timestamp();
        storage::set_agreement(&env, &agreement);
        events::AgreementSigned {
            id,
            signed_by: signer,
        }
        .publish(&env);
        Ok(())
    }

    /// Either party closes the agreement to new repos (or withdraws an
    /// unsigned proposal). Repos already open are unaffected.
    pub fn terminate_agreement(env: Env, caller: Address, id: u64) -> Result<(), RepoError> {
        caller.require_auth();
        let mut agreement = storage::agreement(&env, id)?;
        if caller != agreement.party_a && caller != agreement.party_b {
            return Err(RepoError::Unauthorized);
        }
        if agreement.status == AgreementStatus::Terminated {
            return Err(RepoError::InvalidStatus);
        }
        agreement.status = AgreementStatus::Terminated;
        storage::set_agreement(&env, &agreement);
        events::AgreementTerminated { id, by: caller }.publish(&env);
        Ok(())
    }

    pub fn agreement(env: Env, id: u64) -> Result<MasterAgreement, RepoError> {
        storage::agreement(&env, id)
    }

    pub fn agreement_count(env: Env) -> u64 {
        storage::count(&env, DataKey::NextAgreementId)
    }

    // ==================================================================
    // Opening and closing
    // ==================================================================

    /// Proposes a repo and escrows the proposer's leg: the seller's
    /// collateral or the buyer's cash. Returns the repo id.
    pub fn propose_repo(env: Env, proposer: Address, terms: RepoTerms) -> Result<u64, RepoError> {
        proposer.require_auth();
        let config = storage::config(&env);
        if config.paused {
            return Err(RepoError::Paused);
        }
        if proposer != terms.seller && proposer != terms.buyer {
            return Err(RepoError::Unauthorized);
        }
        let now = env.ledger().timestamp();
        validate_terms(&env, &terms)?;
        if terms.expires_at <= now {
            return Err(RepoError::ProposalExpired);
        }

        let id = storage::next_id(&env, DataKey::NextRepoId);
        let repo = Repo {
            id,
            agreement_id: terms.agreement_id,
            seller: terms.seller,
            buyer: terms.buyer,
            proposer: proposer.clone(),
            kind: terms.kind,
            status: RepoStatus::Proposed,
            cash_asset: terms.cash_asset,
            principal: terms.purchase_price,
            rate_bps: terms.rate_bps,
            day_count: terms.day_count,
            collateral_asset: terms.collateral_asset,
            collateral_units: terms.collateral_units,
            cash_margin: 0,
            margin_method: terms.margin_method,
            margin_bps: terms.margin_bps,
            min_transfer: terms.min_transfer,
            term_secs: terms.term_secs,
            notice_secs: terms.notice_secs,
            max_rolls: terms.max_rolls,
            early_termination: terms.early_termination,
            confirmation_hash: terms.confirmation_hash,
            expires_at: terms.expires_at,
            created_at: now,
            opened_at: 0,
            accrual_start: 0,
            maturity: 0,
            roll_count: 0,
            rolling_stopped: false,
            closed_at: 0,
        };
        storage::set_repo(&env, &repo);
        storage::extend_instance(&env);

        // Escrow the proposer's leg. If the transfer fails (not enough
        // balance, frozen account...) the whole proposal is rolled back.
        let this = env.current_contract_address();
        if proposer == repo.seller {
            send(
                &env,
                &repo.collateral_asset,
                &repo.seller,
                &this,
                repo.collateral_units,
            );
        } else {
            send(&env, &repo.cash_asset, &repo.buyer, &this, repo.principal);
        }

        events::RepoProposed {
            id,
            agreement_id: repo.agreement_id,
            proposer,
            seller: repo.seller,
            buyer: repo.buyer,
            kind: repo.kind,
            purchase_price: repo.principal,
            collateral_units: repo.collateral_units,
        }
        .publish(&env);
        Ok(id)
    }

    /// The proposer withdraws a proposal that has not been accepted, and gets
    /// its escrowed leg back.
    pub fn cancel_repo(env: Env, id: u64) -> Result<(), RepoError> {
        let mut repo = storage::repo(&env, id)?;
        if repo.status != RepoStatus::Proposed {
            return Err(RepoError::InvalidStatus);
        }
        repo.proposer.require_auth();

        repo.status = RepoStatus::Cancelled;
        repo.closed_at = env.ledger().timestamp();
        storage::set_repo(&env, &repo);

        let this = env.current_contract_address();
        if repo.proposer == repo.seller {
            send(
                &env,
                &repo.collateral_asset,
                &this,
                &repo.seller,
                repo.collateral_units,
            );
        } else {
            send(&env, &repo.cash_asset, &this, &repo.buyer, repo.principal);
        }
        events::RepoCancelled { id }.publish(&env);
        Ok(())
    }

    /// The other party accepts. Both legs settle in this one transaction:
    /// cash reaches the seller and collateral reaches the contract (held for
    /// the buyer), or neither happens.
    pub fn accept_repo(env: Env, id: u64) -> Result<(), RepoError> {
        let config = storage::config(&env);
        if config.paused {
            return Err(RepoError::Paused);
        }
        let mut repo = storage::repo(&env, id)?;
        if repo.status != RepoStatus::Proposed {
            return Err(RepoError::InvalidStatus);
        }
        let now = env.ledger().timestamp();
        if now > repo.expires_at {
            return Err(RepoError::ProposalExpired);
        }
        let seller_proposed = repo.proposer == repo.seller;
        let acceptor = if seller_proposed {
            repo.buyer.clone()
        } else {
            repo.seller.clone()
        };
        acceptor.require_auth();

        // Re-check everything that may have changed since the proposal.
        storage::require_approved(&env, &repo.seller)?;
        storage::require_approved(&env, &repo.buyer)?;
        let agreement = storage::agreement(&env, repo.agreement_id)?;
        if agreement.status != AgreementStatus::Active {
            return Err(RepoError::AgreementNotActive);
        }
        require_enabled_assets(&env, &repo.cash_asset, &repo.collateral_asset)?;

        // Initial margin: the collateral must cover the purchase price after
        // the haircut (or margin ratio), at a validated price.
        let valuation = value_position(
            &env,
            &config,
            &repo,
            &repo.collateral_asset,
            repo.collateral_units,
            repo.margin_bps,
            repo.principal,
            0,
        )?;
        if valuation.exposure > 0 {
            return Err(RepoError::InsufficientCollateral);
        }

        repo.status = RepoStatus::Active;
        repo.opened_at = now;
        repo.accrual_start = now;
        repo.maturity = match repo.kind {
            RepoKind::Fixed | RepoKind::Rolling => now + repo.term_secs,
            RepoKind::Open => 0,
        };
        storage::set_repo(&env, &repo);

        // Delivery versus payment.
        let this = env.current_contract_address();
        if seller_proposed {
            // Collateral is already in escrow; the buyer pays the seller.
            send(
                &env,
                &repo.cash_asset,
                &repo.buyer,
                &repo.seller,
                repo.principal,
            );
        } else {
            // Cash is already in escrow; the seller delivers collateral and
            // the escrowed cash is released to the seller.
            send(
                &env,
                &repo.collateral_asset,
                &repo.seller,
                &this,
                repo.collateral_units,
            );
            send(&env, &repo.cash_asset, &this, &repo.seller, repo.principal);
        }

        events::RepoOpened {
            id,
            purchase_price: repo.principal,
            collateral_units: repo.collateral_units,
            maturity: repo.maturity,
        }
        .publish(&env);
        Ok(())
    }

    /// The seller pays the repurchase price and receives the collateral back,
    /// in one transaction. Any cash margin held is applied to the price first.
    ///
    /// Fixed and rolling repos close on or after the repurchase date (or
    /// earlier if `early_termination` was agreed). Open repos can be closed by
    /// the seller at any time.
    pub fn repurchase(env: Env, id: u64) -> Result<i128, RepoError> {
        let mut repo = load_active(&env, id)?;
        repo.seller.require_auth();
        let now = env.ledger().timestamp();

        let may_close = match repo.kind {
            RepoKind::Open => true,
            RepoKind::Fixed | RepoKind::Rolling => repo.early_termination || now >= repo.maturity,
        };
        if !may_close {
            return Err(RepoError::NotMatured);
        }

        let repurchase_price = repurchase_price_at(&env, &repo, now)?;
        let margin_applied = core::cmp::min(repo.cash_margin, repurchase_price);
        let margin_refund = repo.cash_margin - margin_applied;
        let seller_pays = repurchase_price - margin_applied;
        let pending = storage::substitution(&env, id);

        repo.status = RepoStatus::Closed;
        repo.closed_at = now;
        storage::set_repo(&env, &repo);
        storage::clear_margin_call(&env, id);
        storage::clear_substitution(&env, id);

        // Delivery versus payment, in reverse.
        let this = env.current_contract_address();
        send(
            &env,
            &repo.cash_asset,
            &repo.seller,
            &repo.buyer,
            seller_pays,
        );
        send(&env, &repo.cash_asset, &this, &repo.buyer, margin_applied);
        send(&env, &repo.cash_asset, &this, &repo.seller, margin_refund);
        send(
            &env,
            &repo.collateral_asset,
            &this,
            &repo.seller,
            repo.collateral_units,
        );
        if let Some(pending) = pending {
            send(
                &env,
                &pending.new_asset,
                &this,
                &repo.seller,
                pending.new_units,
            );
        }

        events::RepoRepurchased {
            id,
            repurchase_price,
            cash_margin_applied: margin_applied,
            collateral_units: repo.collateral_units,
        }
        .publish(&env);
        Ok(repurchase_price)
    }

    // ==================================================================
    // Rolling, open-repo termination
    // ==================================================================

    /// Rolls a rolling repo into its next term once the current term has
    /// ended. The accrued price differential is capitalised into the
    /// purchase price, so no tokens move. The rolled position is then valued
    /// and a margin call is opened if it is short.
    ///
    /// Callable by the keeper or either party.
    pub fn roll(env: Env, caller: Address, id: u64) -> Result<(), RepoError> {
        caller.require_auth();
        let config = storage::config(&env);
        if config.paused {
            return Err(RepoError::Paused);
        }
        let mut repo = load_active(&env, id)?;
        if caller != config.keeper && caller != repo.seller && caller != repo.buyer {
            return Err(RepoError::Unauthorized);
        }
        if repo.kind != RepoKind::Rolling {
            return Err(RepoError::WrongKind);
        }
        if rolling_finished(&repo) {
            return Err(RepoError::RollingStopped);
        }
        let now = env.ledger().timestamp();
        if now < repo.maturity {
            return Err(RepoError::NotMatured);
        }
        if let Some(call) = storage::margin_call(&env, id) {
            if now > call.deadline {
                return Err(RepoError::MarginCallOverdue);
            }
        }

        let repurchase_price = repurchase_price_at(&env, &repo, now)?;
        let capitalised = repurchase_price - repo.principal;
        repo.principal = repurchase_price;
        repo.accrual_start = now;
        repo.maturity = now + repo.term_secs;
        repo.roll_count += 1;

        // A roll needs a valid price: a position must not roll blind.
        let valuation = value_position(
            &env,
            &config,
            &repo,
            &repo.collateral_asset,
            repo.collateral_units,
            repo.margin_bps,
            repurchase_price,
            repo.cash_margin,
        )?;
        storage::set_repo(&env, &repo);

        events::RepoRolled {
            id,
            roll_count: repo.roll_count,
            capitalised,
            principal: repo.principal,
            maturity: repo.maturity,
        }
        .publish(&env);

        if valuation.exposure > repo.min_transfer && storage::margin_call(&env, id).is_none() {
            open_margin_call(
                &env,
                &repo,
                valuation.exposure,
                &env.current_contract_address(),
            )?;
        }
        Ok(())
    }

    /// Either party declines further rolls. The repo then ends at the current
    /// repurchase date like a fixed-term repo.
    pub fn stop_rolling(env: Env, caller: Address, id: u64) -> Result<(), RepoError> {
        caller.require_auth();
        let mut repo = load_active(&env, id)?;
        require_party(&repo, &caller)?;
        if repo.kind != RepoKind::Rolling {
            return Err(RepoError::WrongKind);
        }
        if repo.rolling_stopped {
            return Err(RepoError::InvalidStatus);
        }
        repo.rolling_stopped = true;
        storage::set_repo(&env, &repo);
        events::RollingStopped { id, by: caller }.publish(&env);
        Ok(())
    }

    /// Either party demands termination of an open repo. The repurchase date
    /// becomes now plus the agreed notice period. Returns that date.
    pub fn demand_termination(env: Env, caller: Address, id: u64) -> Result<u64, RepoError> {
        caller.require_auth();
        let mut repo = load_active(&env, id)?;
        require_party(&repo, &caller)?;
        if repo.kind != RepoKind::Open {
            return Err(RepoError::WrongKind);
        }
        let termination_date = env.ledger().timestamp() + repo.notice_secs;
        if repo.maturity != 0 && repo.maturity <= termination_date {
            // An earlier demand already stands.
            return Err(RepoError::InvalidStatus);
        }
        repo.maturity = termination_date;
        storage::set_repo(&env, &repo);
        events::TerminationDemanded {
            id,
            by: caller,
            termination_date,
        }
        .publish(&env);
        Ok(termination_date)
    }

    // ==================================================================
    // Margin
    // ==================================================================

    /// Opens a margin call when the buyer's exposure exceeds the minimum
    /// transfer amount. The seller must deliver by the agreement's margin
    /// deadline. Callable by the buyer or the keeper.
    pub fn issue_margin_call(env: Env, caller: Address, id: u64) -> Result<MarginCall, RepoError> {
        caller.require_auth();
        let config = storage::config(&env);
        let repo = load_active(&env, id)?;
        if caller != config.keeper && caller != repo.buyer {
            return Err(RepoError::Unauthorized);
        }
        if storage::margin_call(&env, id).is_some() {
            return Err(RepoError::MarginCallOutstanding);
        }
        let valuation = current_exposure(&env, &config, &repo)?;
        if valuation.exposure <= repo.min_transfer {
            return Err(RepoError::NoMarginDeficit);
        }
        open_margin_call(&env, &repo, valuation.exposure, &caller)
    }

    /// The seller delivers more collateral (margin securities).
    pub fn post_margin(env: Env, id: u64, units: i128) -> Result<(), RepoError> {
        if units <= 0 {
            return Err(RepoError::InvalidAmount);
        }
        let config = storage::config(&env);
        let mut repo = load_active(&env, id)?;
        repo.seller.require_auth();

        let before = current_exposure(&env, &config, &repo).ok();
        repo.collateral_units += units;
        storage::set_repo(&env, &repo);
        send(
            &env,
            &repo.collateral_asset,
            &repo.seller,
            &env.current_contract_address(),
            units,
        );
        events::MarginPosted { id, units, cash: 0 }.publish(&env);

        let after = current_exposure(&env, &config, &repo).ok();
        let reduction = match (before, &after) {
            (Some(b), Some(a)) => Some(b.exposure - a.exposure),
            _ => None,
        };
        update_margin_call(&env, &repo, reduction, after.map(|a| a.exposure));
        Ok(())
    }

    /// The seller delivers cash margin.
    pub fn post_cash_margin(env: Env, id: u64, amount: i128) -> Result<(), RepoError> {
        if amount <= 0 {
            return Err(RepoError::InvalidAmount);
        }
        let config = storage::config(&env);
        let mut repo = load_active(&env, id)?;
        repo.seller.require_auth();

        repo.cash_margin += amount;
        storage::set_repo(&env, &repo);
        send(
            &env,
            &repo.cash_asset,
            &repo.seller,
            &env.current_contract_address(),
            amount,
        );
        events::MarginPosted {
            id,
            units: 0,
            cash: amount,
        }
        .publish(&env);

        // Cash reduces exposure one-for-one, with or without a price.
        let after = current_exposure(&env, &config, &repo).ok();
        update_margin_call(&env, &repo, Some(amount), after.map(|a| a.exposure));
        Ok(())
    }

    /// The seller takes back excess collateral and/or cash margin. Allowed
    /// only with no margin call outstanding, and only if the repo stays fully
    /// collateralised afterwards.
    pub fn withdraw_excess(
        env: Env,
        id: u64,
        units: i128,
        cash: i128,
    ) -> Result<Exposure, RepoError> {
        if units < 0 || cash < 0 || (units == 0 && cash == 0) {
            return Err(RepoError::InvalidAmount);
        }
        let config = storage::config(&env);
        let mut repo = load_active(&env, id)?;
        repo.seller.require_auth();
        if storage::margin_call(&env, id).is_some() {
            return Err(RepoError::MarginCallOutstanding);
        }
        if storage::substitution(&env, id).is_some() {
            return Err(RepoError::SubstitutionPending);
        }
        if units > repo.collateral_units || cash > repo.cash_margin {
            return Err(RepoError::WithdrawalTooLarge);
        }

        repo.collateral_units -= units;
        repo.cash_margin -= cash;
        let valuation = current_exposure(&env, &config, &repo)?;
        if valuation.exposure > 0 {
            return Err(RepoError::WithdrawalTooLarge);
        }
        storage::set_repo(&env, &repo);

        let this = env.current_contract_address();
        send(&env, &repo.collateral_asset, &this, &repo.seller, units);
        send(&env, &repo.cash_asset, &this, &repo.seller, cash);
        events::ExcessWithdrawn { id, units, cash }.publish(&env);
        Ok(valuation)
    }

    /// Re-values a repo with a margin call outstanding and clears the call if
    /// the deficit is gone (for example because the price recovered).
    /// Anyone can call it. Returns true if the call was cleared.
    pub fn refresh_margin_call(env: Env, id: u64) -> Result<bool, RepoError> {
        let config = storage::config(&env);
        let repo = load_active(&env, id)?;
        if storage::margin_call(&env, id).is_none() {
            return Ok(false);
        }
        let valuation = current_exposure(&env, &config, &repo)?;
        if valuation.exposure <= repo.min_transfer {
            storage::clear_margin_call(&env, id);
            events::MarginCallMet { id }.publish(&env);
            return Ok(true);
        }
        Ok(false)
    }

    // ==================================================================
    // Collateral substitution (GMRA para 8, MRA para 9)
    // ==================================================================

    /// The seller offers new collateral in place of the current collateral
    /// and escrows it. Nothing changes until the buyer approves.
    pub fn request_substitution(
        env: Env,
        id: u64,
        new_asset: Address,
        new_units: i128,
        new_margin_bps: u32,
    ) -> Result<(), RepoError> {
        let repo = load_active(&env, id)?;
        repo.seller.require_auth();
        if storage::substitution(&env, id).is_some() {
            return Err(RepoError::SubstitutionPending);
        }
        if new_asset == repo.collateral_asset {
            return Err(RepoError::SameCollateral);
        }
        if new_units <= 0 {
            return Err(RepoError::InvalidAmount);
        }
        let info = storage::collateral_asset(&env, &new_asset)
            .filter(|c| c.enabled)
            .ok_or(RepoError::CollateralNotEnabled)?;
        if !math::margin_is_valid(repo.margin_method, new_margin_bps, info.min_haircut_bps) {
            return Err(RepoError::InvalidMargin);
        }

        let pending = PendingSubstitution {
            new_asset: new_asset.clone(),
            new_units,
            new_margin_bps,
            requested_at: env.ledger().timestamp(),
        };
        storage::set_substitution(&env, id, &pending);
        send(
            &env,
            &new_asset,
            &repo.seller,
            &env.current_contract_address(),
            new_units,
        );
        events::SubstitutionRequested {
            id,
            new_asset,
            new_units,
        }
        .publish(&env);
        Ok(())
    }

    /// The buyer agrees to the substitution. If the new collateral fully
    /// covers the repurchase price, the old collateral goes back to the seller
    /// and the new collateral takes its place, in one transaction.
    pub fn approve_substitution(env: Env, id: u64) -> Result<Exposure, RepoError> {
        let config = storage::config(&env);
        let mut repo = load_active(&env, id)?;
        repo.buyer.require_auth();
        let pending = storage::substitution(&env, id).ok_or(RepoError::NoSubstitutionPending)?;

        let now = env.ledger().timestamp();
        let repurchase_price = repurchase_price_at(&env, &repo, now)?;
        let valuation = value_position(
            &env,
            &config,
            &repo,
            &pending.new_asset,
            pending.new_units,
            pending.new_margin_bps,
            repurchase_price,
            repo.cash_margin,
        )?;
        if valuation.exposure > 0 {
            return Err(RepoError::InsufficientCollateral);
        }

        let old_asset = repo.collateral_asset.clone();
        let old_units = repo.collateral_units;
        repo.collateral_asset = pending.new_asset.clone();
        repo.collateral_units = pending.new_units;
        repo.margin_bps = pending.new_margin_bps;
        storage::set_repo(&env, &repo);
        storage::clear_substitution(&env, id);
        if storage::margin_call(&env, id).is_some() && valuation.exposure <= repo.min_transfer {
            storage::clear_margin_call(&env, id);
            events::MarginCallMet { id }.publish(&env);
        }

        send(
            &env,
            &old_asset,
            &env.current_contract_address(),
            &repo.seller,
            old_units,
        );
        events::SubstitutionApproved {
            id,
            old_asset,
            old_units,
            new_asset: pending.new_asset,
            new_units: pending.new_units,
        }
        .publish(&env);
        Ok(valuation)
    }

    /// The seller withdraws, or the buyer rejects, a pending substitution.
    /// The escrowed new collateral returns to the seller.
    pub fn cancel_substitution(env: Env, caller: Address, id: u64) -> Result<(), RepoError> {
        caller.require_auth();
        let repo = load_active(&env, id)?;
        require_party(&repo, &caller)?;
        let pending = storage::substitution(&env, id).ok_or(RepoError::NoSubstitutionPending)?;
        storage::clear_substitution(&env, id);
        send(
            &env,
            &pending.new_asset,
            &env.current_contract_address(),
            &repo.seller,
            pending.new_units,
        );
        events::SubstitutionCancelled { id, by: caller }.publish(&env);
        Ok(())
    }

    // ==================================================================
    // Events of Default and close-out (GMRA para 10, MRA para 11)
    // ==================================================================

    /// Which Event of Default, if any, the buyer could act on right now.
    pub fn default_reason(env: Env, id: u64) -> Result<DefaultReason, RepoError> {
        let config = storage::config(&env);
        let repo = storage::repo(&env, id)?;
        Ok(detect_default(&env, &config, &repo).unwrap_or(DefaultReason::None))
    }

    /// The buyer (non-defaulting party) closes out a repo in default.
    ///
    /// The repurchase price is due now. Cash margin is applied first; then
    /// the buyer receives collateral worth what remains owed, valued at the
    /// adapter's price (rounded up in the buyer's favour). The seller gets
    /// back any collateral and cash left over. If the collateral is not
    /// enough, the remainder is recorded as a shortfall: an unsecured claim
    /// the buyer pursues under the master agreement.
    pub fn declare_default(env: Env, id: u64) -> Result<CloseOut, RepoError> {
        let config = storage::config(&env);
        let mut repo = load_active(&env, id)?;
        repo.buyer.require_auth();

        let reason = detect_default(&env, &config, &repo)?;
        if reason == DefaultReason::None {
            return Err(RepoError::NotInDefault);
        }

        let now = env.ledger().timestamp();
        let repurchase_price = repurchase_price_at(&env, &repo, now)?;
        let cash =
            storage::cash_asset(&env, &repo.cash_asset).ok_or(RepoError::CashAssetNotEnabled)?;
        let collateral = storage::collateral_asset(&env, &repo.collateral_asset)
            .ok_or(RepoError::CollateralNotEnabled)?;
        let price = oracle::fetch(
            &env,
            &config.price_adapter,
            &repo.collateral_asset,
            &cash.currency,
        )?;

        // 1. Cash margin first.
        let cash_applied = core::cmp::min(repo.cash_margin, repurchase_price);
        let cash_returned = repo.cash_margin - cash_applied;
        let still_owed = repurchase_price - cash_applied;

        // 2. Then collateral, up to what is still owed.
        let mut units_to_buyer = math::units_for_value(
            &env,
            still_owed,
            price.value,
            collateral.decimals,
            cash.decimals,
        )?;
        if units_to_buyer > repo.collateral_units {
            units_to_buyer = repo.collateral_units;
        }
        let units_to_seller = repo.collateral_units - units_to_buyer;
        let value_to_buyer = math::market_value(
            &env,
            units_to_buyer,
            price.value,
            collateral.decimals,
            cash.decimals,
        )?;
        let shortfall = core::cmp::max(0, still_owed - value_to_buyer);

        repo.status = RepoStatus::Defaulted;
        repo.closed_at = now;
        storage::set_repo(&env, &repo);
        storage::clear_margin_call(&env, id);

        // Pay the buyer. These transfers must succeed.
        let this = env.current_contract_address();
        send(&env, &repo.cash_asset, &this, &repo.buyer, cash_applied);
        send(
            &env,
            &repo.collateral_asset,
            &this,
            &repo.buyer,
            units_to_buyer,
        );

        // Return the seller's surplus. A frozen or de-listed seller must not
        // block the buyer's close-out, so failures are recorded for a later
        // claim instead of reverting.
        let seller_units_pending =
            if try_send(&env, &repo.collateral_asset, &repo.seller, units_to_seller) {
                0
            } else {
                units_to_seller
            };
        let seller_cash_pending = if try_send(&env, &repo.cash_asset, &repo.seller, cash_returned) {
            0
        } else {
            cash_returned
        };
        if let Some(pending) = storage::substitution(&env, id) {
            if try_send(&env, &pending.new_asset, &repo.seller, pending.new_units) {
                storage::clear_substitution(&env, id);
            }
        }

        let record = CloseOut {
            reason,
            declared_at: now,
            repurchase_price,
            price: price.value,
            cash_applied,
            cash_returned,
            units_to_buyer,
            units_to_seller,
            shortfall,
            seller_units_pending,
            seller_cash_pending,
        };
        storage::set_close_out(&env, id, &record);

        events::DefaultClosedOut {
            id,
            reason,
            repurchase_price,
            price: price.value,
            cash_applied,
            units_to_buyer,
            units_to_seller,
            shortfall,
        }
        .publish(&env);
        Ok(record)
    }

    /// After a close-out, the seller collects any surplus that could not be
    /// delivered at the time.
    pub fn claim_close_out(env: Env, id: u64) -> Result<(), RepoError> {
        let repo = storage::repo(&env, id)?;
        if repo.status != RepoStatus::Defaulted {
            return Err(RepoError::InvalidStatus);
        }
        repo.seller.require_auth();
        let mut record = storage::close_out(&env, id).ok_or(RepoError::NothingToClaim)?;
        let pending_substitution = storage::substitution(&env, id);
        if record.seller_units_pending == 0
            && record.seller_cash_pending == 0
            && pending_substitution.is_none()
        {
            return Err(RepoError::NothingToClaim);
        }

        let units = record.seller_units_pending;
        let cash = record.seller_cash_pending;
        record.seller_units_pending = 0;
        record.seller_cash_pending = 0;
        storage::set_close_out(&env, id, &record);
        storage::clear_substitution(&env, id);

        let this = env.current_contract_address();
        send(&env, &repo.collateral_asset, &this, &repo.seller, units);
        send(&env, &repo.cash_asset, &this, &repo.seller, cash);
        if let Some(pending) = pending_substitution {
            send(
                &env,
                &pending.new_asset,
                &this,
                &repo.seller,
                pending.new_units,
            );
        }
        events::CloseOutClaimed { id, units, cash }.publish(&env);
        Ok(())
    }

    // ==================================================================
    // Views and housekeeping
    // ==================================================================

    pub fn repo(env: Env, id: u64) -> Result<Repo, RepoError> {
        storage::repo(&env, id)
    }

    pub fn repo_count(env: Env) -> u64 {
        storage::count(&env, DataKey::NextRepoId)
    }

    /// The repurchase price of an active repo if it closed now.
    pub fn repurchase_price(env: Env, id: u64) -> Result<i128, RepoError> {
        let repo = load_active(&env, id)?;
        repurchase_price_at(&env, &repo, env.ledger().timestamp())
    }

    /// A live valuation of an active repo.
    pub fn exposure(env: Env, id: u64) -> Result<Exposure, RepoError> {
        let config = storage::config(&env);
        let repo = load_active(&env, id)?;
        current_exposure(&env, &config, &repo)
    }

    pub fn margin_call(env: Env, id: u64) -> Option<MarginCall> {
        storage::margin_call(&env, id)
    }

    pub fn substitution(env: Env, id: u64) -> Option<PendingSubstitution> {
        storage::substitution(&env, id)
    }

    pub fn close_out(env: Env, id: u64) -> Option<CloseOut> {
        storage::close_out(&env, id)
    }

    /// Extends the storage lifetime of a repo's entries. Anyone can call it;
    /// the backend keeper does so for long-dated repos.
    pub fn extend_ttl(env: Env, id: u64) -> Result<(), RepoError> {
        storage::repo(&env, id)?;
        storage::extend_repo(&env, id);
        storage::extend_instance(&env);
        Ok(())
    }
}

// ======================================================================
// Internal helpers
// ======================================================================

fn require_admin(env: &Env) -> Config {
    let config = storage::config(env);
    config.admin.require_auth();
    config
}

fn save_config(env: &Env, config: &Config) {
    storage::set_config(env, config);
    events::ConfigUpdated {
        admin: config.admin.clone(),
        price_adapter: config.price_adapter.clone(),
        keeper: config.keeper.clone(),
        paused: config.paused,
    }
    .publish(env);
}

fn load_active(env: &Env, id: u64) -> Result<Repo, RepoError> {
    let repo = storage::repo(env, id)?;
    if repo.status != RepoStatus::Active {
        return Err(RepoError::InvalidStatus);
    }
    Ok(repo)
}

fn require_party(repo: &Repo, caller: &Address) -> Result<(), RepoError> {
    if caller != &repo.seller && caller != &repo.buyer {
        return Err(RepoError::Unauthorized);
    }
    Ok(())
}

fn rolling_finished(repo: &Repo) -> bool {
    repo.rolling_stopped || (repo.max_rolls > 0 && repo.roll_count >= repo.max_rolls)
}

fn require_enabled_assets(
    env: &Env,
    cash: &Address,
    collateral: &Address,
) -> Result<(), RepoError> {
    storage::cash_asset(env, cash)
        .filter(|c| c.enabled)
        .ok_or(RepoError::CashAssetNotEnabled)?;
    storage::collateral_asset(env, collateral)
        .filter(|c| c.enabled)
        .ok_or(RepoError::CollateralNotEnabled)?;
    Ok(())
}

/// Checks proposed terms against the allowlists, the agreement and the
/// rules for each repo kind.
fn validate_terms(env: &Env, terms: &RepoTerms) -> Result<(), RepoError> {
    if terms.seller == terms.buyer {
        return Err(RepoError::SameParty);
    }
    storage::require_approved(env, &terms.seller)?;
    storage::require_approved(env, &terms.buyer)?;

    let agreement = storage::agreement(env, terms.agreement_id)?;
    if agreement.status != AgreementStatus::Active {
        return Err(RepoError::AgreementNotActive);
    }
    let same_parties = (agreement.party_a == terms.seller && agreement.party_b == terms.buyer)
        || (agreement.party_a == terms.buyer && agreement.party_b == terms.seller);
    if !same_parties {
        return Err(RepoError::AgreementPartyMismatch);
    }

    require_enabled_assets(env, &terms.cash_asset, &terms.collateral_asset)?;
    let collateral = storage::collateral_asset(env, &terms.collateral_asset).unwrap();

    if terms.purchase_price <= 0 || terms.collateral_units <= 0 || terms.min_transfer < 0 {
        return Err(RepoError::InvalidAmount);
    }
    if !math::margin_is_valid(
        terms.margin_method,
        terms.margin_bps,
        collateral.min_haircut_bps,
    ) {
        return Err(RepoError::InvalidMargin);
    }
    if (terms.rate_bps as i64).abs() > MAX_RATE_BPS {
        return Err(RepoError::InvalidRate);
    }
    let schedule_ok = match terms.kind {
        RepoKind::Fixed => terms.term_secs > 0 && terms.max_rolls == 0,
        RepoKind::Rolling => terms.term_secs > 0,
        RepoKind::Open => terms.term_secs == 0 && terms.max_rolls == 0 && !terms.early_termination,
    };
    if !schedule_ok {
        return Err(RepoError::InvalidSchedule);
    }
    Ok(())
}

/// Purchase price plus the price differential accrued to `now`.
fn repurchase_price_at(env: &Env, repo: &Repo, now: u64) -> Result<i128, RepoError> {
    let elapsed = now.saturating_sub(repo.accrual_start);
    let differential =
        math::price_differential(env, repo.principal, repo.rate_bps, repo.day_count, elapsed)?;
    Ok(core::cmp::max(0, repo.principal + differential))
}

fn current_exposure(env: &Env, config: &Config, repo: &Repo) -> Result<Exposure, RepoError> {
    let repurchase_price = repurchase_price_at(env, repo, env.ledger().timestamp())?;
    value_position(
        env,
        config,
        repo,
        &repo.collateral_asset,
        repo.collateral_units,
        repo.margin_bps,
        repurchase_price,
        repo.cash_margin,
    )
}

/// Values `units` of `collateral_asset` against `repurchase_price`, using the
/// repo's margin method and the given haircut / margin ratio.
#[allow(clippy::too_many_arguments)]
fn value_position(
    env: &Env,
    config: &Config,
    repo: &Repo,
    collateral_asset: &Address,
    units: i128,
    margin_bps: u32,
    repurchase_price: i128,
    cash_margin: i128,
) -> Result<Exposure, RepoError> {
    // Existing positions stay valued even if an asset was later disabled for
    // new business, so look the assets up without the `enabled` filter.
    let cash = storage::cash_asset(env, &repo.cash_asset).ok_or(RepoError::CashAssetNotEnabled)?;
    let collateral =
        storage::collateral_asset(env, collateral_asset).ok_or(RepoError::CollateralNotEnabled)?;
    let price = oracle::fetch(env, &config.price_adapter, collateral_asset, &cash.currency)?;

    let market_value =
        math::market_value(env, units, price.value, collateral.decimals, cash.decimals)?;
    let adjusted_value = math::adjusted_value(env, repo.margin_method, margin_bps, market_value)?;
    let exposure = math::exposure(
        env,
        repo.margin_method,
        margin_bps,
        repurchase_price,
        market_value,
        cash_margin,
    )?;
    let units_to_cure = math::units_to_cure(
        env,
        repo.margin_method,
        margin_bps,
        exposure,
        price.value,
        collateral.decimals,
        cash.decimals,
    )?;

    Ok(Exposure {
        repurchase_price,
        price: price.value,
        price_timestamp: price.timestamp,
        market_value,
        adjusted_value,
        cash_margin,
        exposure,
        units_to_cure,
    })
}

fn open_margin_call(
    env: &Env,
    repo: &Repo,
    amount: i128,
    issued_by: &Address,
) -> Result<MarginCall, RepoError> {
    let agreement = storage::agreement(env, repo.agreement_id)?;
    let now = env.ledger().timestamp();
    let call = MarginCall {
        amount,
        covered: 0,
        issued_at: now,
        deadline: now + agreement.terms.margin_deadline_secs,
        issued_by: issued_by.clone(),
    };
    storage::set_margin_call(env, repo.id, &call);
    events::MarginCallIssued {
        id: repo.id,
        amount,
        deadline: call.deadline,
        issued_by: issued_by.clone(),
    }
    .publish(env);
    Ok(call)
}

/// Credits a delivery against an outstanding margin call. The call is met
/// when the value delivered reaches the amount called (GMRA para 4(a)), or
/// when the remaining deficit is within the minimum transfer amount.
fn update_margin_call(
    env: &Env,
    repo: &Repo,
    reduction: Option<i128>,
    exposure_after: Option<i128>,
) {
    let mut call = match storage::margin_call(env, repo.id) {
        Some(call) => call,
        None => return,
    };
    if let Some(reduction) = reduction {
        call.covered += reduction;
    }
    let deficit_cleared = matches!(exposure_after, Some(e) if e <= repo.min_transfer);
    if call.covered >= call.amount || deficit_cleared {
        storage::clear_margin_call(env, repo.id);
        events::MarginCallMet { id: repo.id }.publish(env);
    } else {
        storage::set_margin_call(env, repo.id, &call);
    }
}

/// Finds an on-chain Event of Default the buyer can act on.
fn detect_default(env: &Env, config: &Config, repo: &Repo) -> Result<DefaultReason, RepoError> {
    if repo.status != RepoStatus::Active {
        return Ok(DefaultReason::None);
    }
    let now = env.ledger().timestamp();

    // Failure to repurchase. A rolling repo that has not been stopped rolls
    // on instead of maturing, so it cannot be in repurchase default.
    let has_final_date =
        repo.maturity != 0 && (repo.kind != RepoKind::Rolling || rolling_finished(repo));
    if has_final_date {
        let agreement = storage::agreement(env, repo.agreement_id)?;
        if now > repo.maturity + agreement.terms.repurchase_grace_secs {
            return Ok(DefaultReason::RepurchaseFailure);
        }
    }

    // Failure to meet a margin call: overdue, and still short.
    if let Some(call) = storage::margin_call(env, repo.id) {
        if now > call.deadline {
            let valuation = current_exposure(env, config, repo)?;
            if valuation.exposure > repo.min_transfer {
                return Ok(DefaultReason::MarginFailure);
            }
        }
    }
    Ok(DefaultReason::None)
}

/// Moves tokens; panics (reverting the transaction) if the token refuses.
fn send(env: &Env, asset: &Address, from: &Address, to: &Address, amount: i128) {
    if amount > 0 {
        TokenClient::new(env, asset).transfer(from, to, &amount);
    }
}

/// Moves tokens out of this contract; returns false instead of reverting if
/// the token refuses (frozen recipient, paused token...).
fn try_send(env: &Env, asset: &Address, to: &Address, amount: i128) -> bool {
    if amount <= 0 {
        return true;
    }
    let client = TokenClient::new(env, asset);
    matches!(
        client.try_transfer(&env.current_contract_address(), to, &amount),
        Ok(Ok(()))
    )
}
