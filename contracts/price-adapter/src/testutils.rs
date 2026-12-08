//! Test double for the Chainlink Data Feeds proxy, used only in unit tests
//! (compiled with `cfg(test)` or the `testutils` feature, never into the
//! deployed wasm). It implements the same `latest_round` signature as the real
//! proxy so the adapter's cross-contract call can be exercised offline.

use soroban_sdk::{contract, contractimpl, contracttype, BytesN, Env, I256};

use crate::chainlink::{ProxyReadError, Round};

#[contracttype]
#[derive(Clone)]
enum MockKey {
    Round(BytesN<32>),
}

#[contract]
pub struct MockChainlinkProxy;

#[contractimpl]
impl MockChainlinkProxy {
    /// Sets the latest round for `data_id`. `answer` uses 18 decimals.
    pub fn set_round(env: Env, data_id: BytesN<32>, answer: i128, timestamp: u64) {
        let round = Round {
            answer: I256::from_i128(&env, answer),
            round_id: env.ledger().sequence() as u64,
            timestamp,
        };
        env.storage()
            .instance()
            .set(&MockKey::Round(data_id), &round);
    }

    /// Removes the round so `latest_round` returns `NoDataPresent`.
    pub fn clear_round(env: Env, data_id: BytesN<32>) {
        env.storage().instance().remove(&MockKey::Round(data_id));
    }

    pub fn latest_round(
        env: Env,
        data_id: BytesN<32>,
        decimals: u32,
    ) -> Result<Round, ProxyReadError> {
        if decimals > 18 {
            return Err(ProxyReadError::InvalidDecimals);
        }
        let mut round: Round = env
            .storage()
            .instance()
            .get(&MockKey::Round(data_id))
            .ok_or(ProxyReadError::NoDataPresent)?;
        if decimals < 18 {
            let scale = I256::from_i128(&env, 10i128.pow(18 - decimals));
            round.answer = round.answer.div(&scale);
        }
        Ok(round)
    }
}
