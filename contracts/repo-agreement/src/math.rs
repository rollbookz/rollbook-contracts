//! Pure arithmetic for accrual, valuation and margin.
//!
//! All amounts are integers in each token's smallest unit. Prices use 18
//! decimals. Rounding always favours the party bearing credit risk:
//! collateral values round down, and the units a seller must deliver round up.

use soroban_sdk::{Env, I256};

use crate::errors::RepoError;
use crate::types::{DayCount, MarginMethod};

/// 100% in basis points.
pub const BPS: i128 = 10_000;
/// Prices carry 18 decimals.
pub const PRICE_DECIMALS: u32 = 18;
const SECONDS_PER_DAY: i128 = 86_400;

fn pow10(decimals: u32) -> i128 {
    10i128.pow(decimals)
}

/// `a * b / c` using 256-bit intermediates, so the product cannot overflow.
/// Rounds down, or up when `round_up` is true. All inputs must be >= 0 and
/// `c` > 0.
pub fn mul_div(env: &Env, a: i128, b: i128, c: i128, round_up: bool) -> Result<i128, RepoError> {
    let a = I256::from_i128(env, a);
    let b = I256::from_i128(env, b);
    let c = I256::from_i128(env, c);
    let product = a.mul(&b);
    let mut quotient = product.div(&c);
    if round_up && product.rem_euclid(&c) != I256::from_i128(env, 0) {
        quotient = quotient.add(&I256::from_i128(env, 1));
    }
    quotient.to_i128().ok_or(RepoError::Overflow)
}

/// Price differential accrued on `principal` over `elapsed_secs`.
///
/// The GMRA defines it as the daily application of the pricing rate to the
/// purchase price on a 360- or 365-day basis. Repos on Stellar can be
/// intraday (the Ascend trade rolled hourly), so this applies the same
/// formula per second: principal x rate x seconds / (10,000 x basis x 86,400).
/// The result truncates toward zero, and is negative when the rate is.
pub fn price_differential(
    env: &Env,
    principal: i128,
    rate_bps: i32,
    day_count: DayCount,
    elapsed_secs: u64,
) -> Result<i128, RepoError> {
    if rate_bps == 0 || elapsed_secs == 0 {
        return Ok(0);
    }
    let basis_days: i128 = match day_count {
        DayCount::Act360 => 360,
        DayCount::Act365 => 365,
    };
    let denominator = BPS * basis_days * SECONDS_PER_DAY;
    let magnitude = mul_div(
        env,
        principal,
        (rate_bps as i128).abs() * (elapsed_secs as i128),
        denominator,
        false,
    )?;
    Ok(if rate_bps < 0 { -magnitude } else { magnitude })
}

/// Market value of `units` of collateral, in cash units. Rounds down.
///
/// `price` is the value of one whole collateral token in the cash currency,
/// with 18 decimals.
pub fn market_value(
    env: &Env,
    units: i128,
    price: i128,
    collateral_decimals: u32,
    cash_decimals: u32,
) -> Result<i128, RepoError> {
    if units == 0 {
        return Ok(0);
    }
    // units / 10^cd tokens x price / 10^18 = value in currency;
    // x 10^cash_decimals to get cash units.
    mul_div(
        env,
        units,
        price
            .checked_mul(pow10(cash_decimals))
            .ok_or(RepoError::Overflow)?,
        pow10(collateral_decimals) * pow10(PRICE_DECIMALS),
        false,
    )
}

/// Collateral units worth at least `value` cash units. Rounds up.
pub fn units_for_value(
    env: &Env,
    value: i128,
    price: i128,
    collateral_decimals: u32,
    cash_decimals: u32,
) -> Result<i128, RepoError> {
    if value <= 0 {
        return Ok(0);
    }
    mul_div(
        env,
        value,
        pow10(collateral_decimals) * pow10(PRICE_DECIMALS),
        price
            .checked_mul(pow10(cash_decimals))
            .ok_or(RepoError::Overflow)?,
        true,
    )
}

/// The value the collateral counts for against the repurchase price.
/// Haircut: MV x (1 - H). Margin ratio: MV / MR. Rounds down.
pub fn adjusted_value(
    env: &Env,
    method: MarginMethod,
    margin_bps: u32,
    market_value: i128,
) -> Result<i128, RepoError> {
    match method {
        MarginMethod::Haircut => mul_div(env, market_value, BPS - margin_bps as i128, BPS, false),
        MarginMethod::MarginRatio => mul_div(env, market_value, BPS, margin_bps as i128, false),
    }
}

/// Transaction exposure net of cash margin, following the GMRA formulas.
///
/// * Haircut (B):      E = R - MV x (1 - H)
/// * Margin ratio (A): E = R x MR - MV, capped at R
///
/// Cash margin already posted by the seller is then subtracted (GMRA para
/// 4(c) nets "Net Margin" provided). Positive means the buyer is exposed.
pub fn exposure(
    env: &Env,
    method: MarginMethod,
    margin_bps: u32,
    repurchase_price: i128,
    market_value: i128,
    cash_margin: i128,
) -> Result<i128, RepoError> {
    let transaction_exposure = match method {
        MarginMethod::Haircut => {
            let covered = adjusted_value(env, method, margin_bps, market_value)?;
            repurchase_price - covered
        }
        MarginMethod::MarginRatio => {
            let required = mul_div(env, repurchase_price.max(0), margin_bps as i128, BPS, true)?;
            core::cmp::min(required - market_value, repurchase_price)
        }
    };
    Ok(transaction_exposure - cash_margin)
}

/// Collateral units that clear a deficit of `deficit` cash units, given the
/// margin method (with a haircut, each unit counts for less than its market
/// value).
pub fn units_to_cure(
    env: &Env,
    method: MarginMethod,
    margin_bps: u32,
    deficit: i128,
    price: i128,
    collateral_decimals: u32,
    cash_decimals: u32,
) -> Result<i128, RepoError> {
    if deficit <= 0 {
        return Ok(0);
    }
    let market_value_needed = match method {
        MarginMethod::Haircut => mul_div(env, deficit, BPS, BPS - margin_bps as i128, true)?,
        MarginMethod::MarginRatio => deficit,
    };
    units_for_value(
        env,
        market_value_needed,
        price,
        collateral_decimals,
        cash_decimals,
    )
}

/// Is `margin_bps` valid for the method, given the asset's minimum haircut?
///
/// For the margin-ratio method, a ratio MR is equivalent to a haircut of
/// 1 - 1/MR, so the floor becomes MR >= 1 / (1 - min_haircut).
pub fn margin_is_valid(method: MarginMethod, margin_bps: u32, min_haircut_bps: u32) -> bool {
    let m = margin_bps as i128;
    let floor = min_haircut_bps as i128;
    match method {
        MarginMethod::Haircut => m >= floor && m < BPS,
        // Ratios are capped at 1000% to keep the arithmetic sane.
        MarginMethod::MarginRatio => {
            (BPS..=10 * BPS).contains(&m) && m * (BPS - floor) >= BPS * BPS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USDC: u32 = 7; // Stellar classic assets have 7 decimals
    const ONE_USD: i128 = 1_000_000_000_000_000_000;

    #[test]
    fn one_year_act360_accrues_365_over_360_of_the_rate() {
        let env = Env::default();
        // 1,000,000.0000000 at 5.00% for 365 days, Act/360.
        let principal = 1_000_000 * 10i128.pow(USDC);
        let pd = price_differential(&env, principal, 500, DayCount::Act360, 365 * 86_400).unwrap();
        // 1,000,000 x 5% x 365/360 = 50,694.4444444
        assert_eq!(pd, 506_944_444_444);
    }

    #[test]
    fn one_hour_act360_matches_the_formula() {
        let env = Env::default();
        // 10,000,000 at 3.98% for one hour: 10,000,000 x 0.0398 / 360 / 24.
        let principal = 10_000_000 * 10i128.pow(USDC);
        let pd = price_differential(&env, principal, 398, DayCount::Act360, 3_600).unwrap();
        assert_eq!(pd, 460_648_148); // 46.0648148 (truncated)
    }

    #[test]
    fn negative_rates_reduce_the_repurchase_price() {
        let env = Env::default();
        let pd = price_differential(&env, 360 * 10i128.pow(USDC), -100, DayCount::Act360, 86_400)
            .unwrap();
        assert_eq!(pd, -100_000); // 360 x -1% / 360 = -0.0100000
    }

    #[test]
    fn market_value_scales_decimals() {
        let env = Env::default();
        // 100 tokens (7 decimals) at 1.02 USD = 102 USD in 7-decimal cash.
        let mv = market_value(&env, 100 * 10i128.pow(7), ONE_USD * 102 / 100, 7, USDC).unwrap();
        assert_eq!(mv, 102 * 10i128.pow(7));
        // 18-decimal collateral against 6-decimal cash.
        let mv = market_value(&env, 3 * 10i128.pow(18), 2 * ONE_USD, 18, 6).unwrap();
        assert_eq!(mv, 6_000_000);
    }

    #[test]
    fn units_for_value_rounds_up() {
        let env = Env::default();
        // Price 3.00: 10 cash units of 7 decimals needs 3.3333334 tokens.
        let units = units_for_value(&env, 10 * 10i128.pow(7), 3 * ONE_USD, 7, 7).unwrap();
        assert_eq!(units, 33_333_334);
        let back = market_value(&env, units, 3 * ONE_USD, 7, 7).unwrap();
        assert!(back >= 10 * 10i128.pow(7));
    }

    #[test]
    fn haircut_exposure_matches_gmra_option_b() {
        let env = Env::default();
        // R = 98, MV = 100, H = 2%: E = 98 - 98 = 0.
        assert_eq!(
            exposure(&env, MarginMethod::Haircut, 200, 98, 100, 0).unwrap(),
            0
        );
        // MV falls to 99: E = 98 - 97.02 -> 98 - 97 = 1 (rounded against the seller).
        assert_eq!(
            exposure(&env, MarginMethod::Haircut, 200, 98, 99, 0).unwrap(),
            1
        );
        // Cash margin of 5 turns it into a seller exposure of 4.
        assert_eq!(
            exposure(&env, MarginMethod::Haircut, 200, 98, 99, 5).unwrap(),
            -4
        );
    }

    #[test]
    fn margin_ratio_exposure_matches_gmra_option_a() {
        let env = Env::default();
        // R = 100, MR = 102%, MV = 102: E = 0.
        assert_eq!(
            exposure(&env, MarginMethod::MarginRatio, 10_200, 100, 102, 0).unwrap(),
            0
        );
        // MV = 0: E would be 102 but is capped at R = 100.
        assert_eq!(
            exposure(&env, MarginMethod::MarginRatio, 10_200, 100, 0, 0).unwrap(),
            100
        );
    }

    #[test]
    fn units_to_cure_accounts_for_the_haircut() {
        let env = Env::default();
        // Deficit 98 with a 2% haircut needs MV 100 -> 100 tokens at 1.00.
        let units = units_to_cure(&env, MarginMethod::Haircut, 200, 98, ONE_USD, 0, 0).unwrap();
        assert_eq!(units, 100);
    }

    #[test]
    fn margin_validation() {
        assert!(margin_is_valid(MarginMethod::Haircut, 200, 200));
        assert!(!margin_is_valid(MarginMethod::Haircut, 199, 200));
        assert!(!margin_is_valid(MarginMethod::Haircut, 10_000, 0));
        // 2% haircut floor -> ratio at least 1/0.98 = 102.04%.
        assert!(margin_is_valid(MarginMethod::MarginRatio, 10_205, 200));
        assert!(!margin_is_valid(MarginMethod::MarginRatio, 10_200, 200));
        assert!(!margin_is_valid(MarginMethod::MarginRatio, 9_999, 0));
    }
}
