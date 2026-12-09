//! Unit tests. Each test builds a fresh environment with:
//! - the real price adapter and a Chainlink proxy test double,
//! - Stellar Asset Contract (SAC) tokens for cash and collateral,
//! - two approved counterparties under a signed GMRA.
//!
//! `rwa.rs` adds OpenZeppelin's own RWA token wasm.

#![cfg(test)]

extern crate std;

mod admin;
mod default;
mod docs;
mod existing_positions;
mod lifecycle;
mod margin;
mod rejections;
mod rolling;
mod rwa;
mod substitution;

use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Ledger},
    token::{StellarAssetClient, TokenClient},
    Address, BytesN, Env, String,
};

use rollbook_price_adapter::{
    testutils::{MockChainlinkProxy, MockChainlinkProxyClient},
    AssetPriceConfig, PriceAdapter, PriceAdapterClient, PriceMode,
};

use crate::{
    AgreementKind, AgreementTerms, DayCount, MarginMethod, RepoAgreement, RepoAgreementClient,
    RepoKind, RepoTerms,
};

/// 1.0 at 18 decimals (prices).
pub const PRICE_ONE: i128 = 1_000_000_000_000_000_000;
/// One whole SAC token (7 decimals).
pub const TOKEN: i128 = 10_000_000;
pub const START: u64 = 1_800_000_000;
pub const DAY: u64 = 86_400;
pub const MARGIN_DEADLINE: u64 = 4 * 3_600;
pub const GRACE: u64 = 3_600;

pub struct Setup<'a> {
    pub env: Env,
    pub repo: RepoAgreementClient<'a>,
    pub adapter: PriceAdapterClient<'a>,
    #[allow(dead_code)]
    pub proxy: MockChainlinkProxyClient<'a>,
    pub admin: Address,
    pub keeper: Address,
    pub publisher: Address,
    pub seller: Address,
    pub buyer: Address,
    pub cash: Address,
    /// Test fund share priced by NAV.
    pub fund: Address,
    /// Second collateral asset priced by the Chainlink test double.
    pub alt: Address,
    #[allow(dead_code)]
    pub alt_feed: BytesN<32>,
    pub agreement_id: u64,
}

impl<'a> Setup<'a> {
    pub fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(START);

        let admin = Address::generate(&env);
        let keeper = Address::generate(&env);
        let publisher = Address::generate(&env);
        let seller = Address::generate(&env);
        let buyer = Address::generate(&env);
        let issuer = Address::generate(&env);

        // Price adapter wired to the Chainlink test double.
        let proxy_id = env.register(MockChainlinkProxy, ());
        let adapter_id = env.register(PriceAdapter, (admin.clone(), proxy_id.clone()));
        let adapter = PriceAdapterClient::new(&env, &adapter_id);
        let proxy = MockChainlinkProxyClient::new(&env, &proxy_id);

        // Tokens.
        let cash = env
            .register_stellar_asset_contract_v2(issuer.clone())
            .address();
        let fund = env
            .register_stellar_asset_contract_v2(issuer.clone())
            .address();
        let alt = env
            .register_stellar_asset_contract_v2(issuer.clone())
            .address();
        let alt_feed = BytesN::from_array(&env, &[9u8; 32]);

        adapter.set_asset(
            &fund,
            &AssetPriceConfig {
                mode: PriceMode::Nav,
                quote: symbol_short!("USD"),
                feed_id: None,
                nav_publisher: Some(publisher.clone()),
                max_feed_age: 0,
                max_nav_age: 2 * DAY,
                max_deviation_bps: 0,
                max_nav_move_bps: 0,
            },
        );
        // Published a minute before the tests start, so a test can publish a new
        // NAV at START.
        adapter.publish_nav(&fund, &PRICE_ONE, &(START - 60));

        adapter.set_asset(
            &alt,
            &AssetPriceConfig {
                mode: PriceMode::Chainlink,
                quote: symbol_short!("USD"),
                feed_id: Some(alt_feed.clone()),
                nav_publisher: None,
                max_feed_age: 2 * DAY,
                max_nav_age: 0,
                max_deviation_bps: 0,
                max_nav_move_bps: 0,
            },
        );
        proxy.set_round(&alt_feed, &(2 * PRICE_ONE), &START);

        // Repo contract and allowlists.
        let repo_id = env.register(
            RepoAgreement,
            (admin.clone(), adapter_id.clone(), keeper.clone()),
        );
        let repo = RepoAgreementClient::new(&env, &repo_id);
        repo.set_counterparty(
            &seller,
            &String::from_str(&env, "Test Dealer A"),
            &String::from_str(&env, ""),
            &true,
        );
        repo.set_counterparty(
            &buyer,
            &String::from_str(&env, "Test Fund B"),
            &String::from_str(&env, ""),
            &true,
        );
        repo.set_cash_asset(&cash, &symbol_short!("USD"), &true);
        repo.set_collateral_asset(&fund, &100, &true);
        repo.set_collateral_asset(&alt, &500, &true);

        // A signed GMRA between the two parties.
        let agreement_id = repo.propose_agreement(
            &seller,
            &buyer,
            &AgreementTerms {
                kind: AgreementKind::Gmra2011,
                document_hash: BytesN::from_array(&env, &[1u8; 32]),
                margin_deadline_secs: MARGIN_DEADLINE,
                repurchase_grace_secs: GRACE,
            },
        );
        repo.sign_agreement(&buyer, &agreement_id);

        // Balances.
        StellarAssetClient::new(&env, &cash).mint(&buyer, &(10_000_000 * TOKEN));
        StellarAssetClient::new(&env, &cash).mint(&seller, &(1_000_000 * TOKEN));
        StellarAssetClient::new(&env, &fund).mint(&seller, &(10_000_000 * TOKEN));
        StellarAssetClient::new(&env, &alt).mint(&seller, &(10_000_000 * TOKEN));

        Setup {
            env,
            repo,
            adapter,
            proxy,
            admin,
            keeper,
            publisher,
            seller,
            buyer,
            cash,
            fund,
            alt,
            alt_feed,
            agreement_id,
        }
    }

    /// Default terms: 1,000,000 cash against 1,030,000 fund shares at NAV 1.00
    /// with a 2% haircut (adjusted value 1,009,400), 4.00% Act/360.
    pub fn terms(&self, kind: RepoKind) -> RepoTerms {
        let term_secs = match kind {
            RepoKind::Fixed => 30 * DAY,
            RepoKind::Rolling => 3_600,
            RepoKind::Open => 0,
        };
        RepoTerms {
            agreement_id: self.agreement_id,
            seller: self.seller.clone(),
            buyer: self.buyer.clone(),
            kind,
            cash_asset: self.cash.clone(),
            purchase_price: 1_000_000 * TOKEN,
            rate_bps: 400,
            day_count: DayCount::Act360,
            collateral_asset: self.fund.clone(),
            collateral_units: 1_030_000 * TOKEN,
            margin_method: MarginMethod::Haircut,
            margin_bps: 200,
            min_transfer: 1_000 * TOKEN,
            term_secs,
            notice_secs: if kind == RepoKind::Open { DAY } else { 0 },
            max_rolls: 0,
            early_termination: false,
            confirmation_hash: BytesN::from_array(&self.env, &[2u8; 32]),
            expires_at: START + DAY,
        }
    }

    /// Proposes (as the seller) and accepts (as the buyer). Returns the id.
    pub fn open(&self, terms: &RepoTerms) -> u64 {
        let id = self.repo.propose_repo(&self.seller, terms);
        self.repo.accept_repo(&id);
        id
    }

    pub fn balance(&self, token: &Address, who: &Address) -> i128 {
        TokenClient::new(&self.env, token).balance(who)
    }

    pub fn advance(&self, secs: u64) {
        let now = self.env.ledger().timestamp();
        self.env.ledger().set_timestamp(now + secs);
    }

    pub fn now(&self) -> u64 {
        self.env.ledger().timestamp()
    }

    /// Publishes a new fund NAV at the current time.
    pub fn set_nav(&self, value: i128) {
        self.adapter.publish_nav(&self.fund, &value, &self.now());
    }

    pub fn contract(&self) -> Address {
        self.repo.address.clone()
    }
}

/// Price differential for the default 4.00% Act/360 terms.
pub fn accrued(principal: i128, secs: u64) -> i128 {
    principal * 400 * secs as i128 / (10_000 * 360 * 86_400)
}
