//! The slice of the Chainlink Data Feeds proxy interface the adapter calls.
//!
//! Source: `contracts/common/interfaces/src/data_feeds_proxy.rs` in
//! github.com/smartcontractkit/chainlink-stellar, and
//! docs.chain.link/data-feeds/stellar. On Stellar a single proxy contract
//! serves every feed; a feed is chosen by its 32-byte `data_id`.
//!
//! Proxy addresses (from the Chainlink docs):
//! - Testnet: CBUF6IADAWPWIDWRTHJNINKXHG2UTIQ6TU2F2HRAXWAI7OT3KJPKK6O4
//! - Mainnet: CDQBHEUGLDHMSUHG4IH33RJBUTMNCZOT4JIAQR4WZFRDZW6DR6S32ZLZ

use soroban_sdk::{contractclient, contracterror, contracttype, BytesN, Env, I256};

/// One round as returned by the proxy. Field names and types must match the
/// proxy exactly, because values cross the contract boundary as maps keyed by
/// field name.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Round {
    pub answer: I256,
    pub round_id: u64,
    /// Observation time in Unix seconds.
    pub timestamp: u64,
}

/// Errors the proxy can return.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ProxyReadError {
    NoDataPresent = 50,
    InvalidDecimals = 51,
    RoundsToZero = 52,
}

/// `contractclient` generates `ChainlinkProxyClient`, a typed wrapper that
/// performs the cross-contract call.
#[allow(dead_code)]
#[contractclient(name = "ChainlinkProxyClient")]
pub trait ChainlinkProxy {
    /// The most recent round for `data_id`, with the answer scaled to `decimals`.
    fn latest_round(env: Env, data_id: BytesN<32>, decimals: u32) -> Result<Round, ProxyReadError>;
}
