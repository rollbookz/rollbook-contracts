#![cfg(test)]

extern crate std;

use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Ledger},
    Address, BytesN, Env,
};

use crate::testutils::{MockChainlinkProxy, MockChainlinkProxyClient};
use crate::{AssetPriceConfig, PriceAdapter, PriceAdapterClient, PriceError, PriceMode};

const ONE: i128 = 1_000_000_000_000_000_000; // 1.0 at 18 decimals
const START: u64 = 1_800_000_000;

struct Setup<'a> {
    env: Env,
    adapter: PriceAdapterClient<'a>,
    proxy: MockChainlinkProxyClient<'a>,
    admin: Address,
    publisher: Address,
    asset: Address,
    feed_id: BytesN<32>,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let admin = Address::generate(&env);
    let publisher = Address::generate(&env);
    let asset = Address::generate(&env);
    let proxy_id = env.register(MockChainlinkProxy, ());
    let adapter_id = env.register(PriceAdapter, (admin.clone(), proxy_id.clone()));

    Setup {
        adapter: PriceAdapterClient::new(&env, &adapter_id),
        proxy: MockChainlinkProxyClient::new(&env, &proxy_id),
        feed_id: BytesN::from_array(&env, &[7u8; 32]),
        env,
        admin,
        publisher,
        asset,
    }
}

fn config(s: &Setup, mode: PriceMode) -> AssetPriceConfig {
    let uses_feed = matches!(mode, PriceMode::Chainlink | PriceMode::ChainlinkWithNav);
    let uses_nav = matches!(mode, PriceMode::Nav | PriceMode::ChainlinkWithNav);
    AssetPriceConfig {
        mode,
        quote: symbol_short!("USD"),
        feed_id: if uses_feed {
            Some(s.feed_id.clone())
        } else {
            None
        },
        nav_publisher: if uses_nav {
            Some(s.publisher.clone())
        } else {
            None
        },
        max_feed_age: 3_600,
        max_nav_age: 86_400,
        max_deviation_bps: 50, // 0.5%
        max_nav_move_bps: 500, // 5% per update
    }
}

#[test]
fn chainlink_price_is_served_when_fresh() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    s.proxy.set_round(&s.feed_id, &(ONE / 4), &(START - 60));

    let price = s.adapter.price(&s.asset);
    assert_eq!(price.value, ONE / 4);
    assert_eq!(price.decimals, 18);
    assert_eq!(price.timestamp, START - 60);
    assert_eq!(price.quote, symbol_short!("USD"));
}

#[test]
fn stale_chainlink_price_is_refused() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    s.proxy.set_round(&s.feed_id, &ONE, &(START - 3_601));
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::FeedStale))
    );
}

#[test]
fn future_and_non_positive_chainlink_answers_are_refused() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));

    s.proxy.set_round(&s.feed_id, &ONE, &(START + 600));
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::FeedFromFuture))
    );

    s.proxy.set_round(&s.feed_id, &0, &START);
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::FeedNonPositive))
    );

    s.proxy.set_round(&s.feed_id, &-ONE, &START);
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::FeedNonPositive))
    );
}

#[test]
fn missing_feed_data_is_reported_as_unavailable() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::FeedUnavailable))
    );
}

#[test]
fn nav_price_requires_a_published_fresh_nav() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::NavMissing))
    );

    s.adapter.publish_nav(&s.asset, &ONE, &(START - 100));
    assert_eq!(s.adapter.price(&s.asset).value, ONE);

    // A day and a bit later the NAV is stale.
    s.env.ledger().set_timestamp(START + 86_400);
    assert_eq!(s.adapter.try_price(&s.asset), Err(Ok(PriceError::NavStale)));
}

#[test]
fn nav_publishing_rules() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 100));

    // Same or earlier as_of is refused.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &(START - 100)),
        Err(Ok(PriceError::NavOutOfOrder))
    );
    // Zero is refused.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &0, &START),
        Err(Ok(PriceError::NavNonPositive))
    );
    // From the future is refused.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &(START + 3_600)),
        Err(Ok(PriceError::NavFromFuture))
    );
    // A 6% jump exceeds the 5% step limit...
    assert_eq!(
        s.adapter
            .try_publish_nav(&s.asset, &(ONE * 106 / 100), &START),
        Err(Ok(PriceError::NavMoveTooLarge))
    );
    // ...a 4% move is fine...
    s.adapter.publish_nav(&s.asset, &(ONE * 104 / 100), &START);
    // ...and the admin can override a large legitimate move.
    s.adapter
        .override_nav(&s.asset, &(ONE * 80 / 100), &(START + 1));
    assert_eq!(s.adapter.nav(&s.asset).unwrap().value, ONE * 80 / 100);
}

#[test]
fn only_the_configured_publisher_can_publish() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &START);
    let auths = s.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, s.publisher);
}

#[test]
fn chainlink_with_nav_uses_the_lower_value_within_the_band() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::ChainlinkWithNav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 10));
    // 0.3% below NAV: inside the 0.5% band.
    s.proxy
        .set_round(&s.feed_id, &(ONE * 997 / 1000), &(START - 20));

    let price = s.adapter.price(&s.asset);
    assert_eq!(price.value, ONE * 997 / 1000);
    assert_eq!(price.timestamp, START - 20);
}

#[test]
fn chainlink_with_nav_refuses_a_wide_gap() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::ChainlinkWithNav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 10));
    // A manipulated feed reading 10% above NAV.
    s.proxy.set_round(&s.feed_id, &(ONE * 110 / 100), &START);
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::DeviationTooHigh))
    );

    let check = s.adapter.check(&s.asset);
    assert_eq!(check.error_code, PriceError::DeviationTooHigh as u32);
    assert_eq!(check.feed.value, ONE * 110 / 100);
    assert_eq!(check.nav.value, ONE);
    assert_eq!(check.price, 0);
}

#[test]
fn chainlink_with_nav_needs_both_sources_fresh() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::ChainlinkWithNav));
    s.proxy.set_round(&s.feed_id, &ONE, &START);
    // No NAV yet: no fallback to Chainlink alone.
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::NavMissing))
    );
}

#[test]
fn frozen_asset_is_refused_until_unfrozen() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &START);

    s.adapter.set_frozen(&s.asset, &true);
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::AssetFrozen))
    );
    s.adapter.set_frozen(&s.asset, &false);
    assert_eq!(s.adapter.price(&s.asset).value, ONE);
}

#[test]
fn invalid_configurations_are_rejected() {
    let s = setup();

    let mut c = config(&s, PriceMode::Chainlink);
    c.feed_id = None;
    assert_eq!(
        s.adapter.try_set_asset(&s.asset, &c),
        Err(Ok(PriceError::InvalidConfig))
    );

    let mut c = config(&s, PriceMode::Nav);
    c.max_nav_age = 0;
    assert_eq!(
        s.adapter.try_set_asset(&s.asset, &c),
        Err(Ok(PriceError::InvalidConfig))
    );

    let mut c = config(&s, PriceMode::ChainlinkWithNav);
    c.max_deviation_bps = 0;
    assert_eq!(
        s.adapter.try_set_asset(&s.asset, &c),
        Err(Ok(PriceError::InvalidConfig))
    );

    let mut c = config(&s, PriceMode::Chainlink);
    c.nav_publisher = Some(s.publisher.clone());
    assert_eq!(
        s.adapter.try_set_asset(&s.asset, &c),
        Err(Ok(PriceError::InvalidConfig))
    );

    assert_eq!(
        s.adapter.try_price(&Address::generate(&s.env)),
        Err(Ok(PriceError::NotConfigured))
    );
}

#[test]
fn admin_actions_require_the_admin() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    let auths = s.env.auths();
    assert_eq!(auths[0].0, s.admin);
}

#[test]
fn nav_calls_need_a_configured_asset_with_a_publisher() {
    let s = setup();
    // Nothing configured for the asset yet.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &START),
        Err(Ok(PriceError::NotConfigured))
    );
    assert_eq!(
        s.adapter.try_override_nav(&s.asset, &ONE, &START),
        Err(Ok(PriceError::NotConfigured))
    );

    // A Chainlink-only asset has no NAV publisher, for the publisher or the admin.
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &START),
        Err(Ok(PriceError::NavNotUsed))
    );
    assert_eq!(
        s.adapter.try_override_nav(&s.asset, &ONE, &START),
        Err(Ok(PriceError::NavNotUsed))
    );
}

#[test]
fn an_override_still_has_to_be_a_valid_nav() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    assert_eq!(
        s.adapter.try_override_nav(&s.asset, &0, &START),
        Err(Ok(PriceError::NavNonPositive))
    );
    assert_eq!(
        s.adapter.try_override_nav(&s.asset, &ONE, &(START + 3_600)),
        Err(Ok(PriceError::NavFromFuture))
    );
    assert!(s.adapter.nav(&s.asset).is_none());
}

#[test]
fn the_publisher_continues_from_an_overridden_nav() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 100));
    // The admin moves the NAV by 20%, far beyond the 5% step limit.
    s.adapter
        .override_nav(&s.asset, &(ONE * 80 / 100), &(START - 50));

    // The step limit now applies from the overridden value, not the old one.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &START),
        Err(Ok(PriceError::NavMoveTooLarge))
    );
    s.adapter.publish_nav(&s.asset, &(ONE * 82 / 100), &START);
    assert_eq!(s.adapter.price(&s.asset).value, ONE * 82 / 100);
}

#[test]
fn check_reports_instead_of_failing() {
    let s = setup();
    // An asset nobody configured: the error code is reported, not raised.
    let unknown = s.adapter.check(&s.asset);
    assert_eq!(unknown.error_code, PriceError::NotConfigured as u32);
    assert_eq!(unknown.price, 0);

    // A healthy Chainlink asset: no error, and the price that would be served.
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    s.proxy.set_round(&s.feed_id, &ONE, &(START - 10));
    let ok = s.adapter.check(&s.asset);
    assert_eq!(ok.error_code, 0);
    assert_eq!(ok.price, ONE);
    assert_eq!(ok.timestamp, START - 10);
}

#[test]
fn removing_an_asset_forgets_its_configuration_and_freeze() {
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 10));
    s.adapter.set_frozen(&s.asset, &true);
    assert!(s.adapter.is_frozen(&s.asset));

    s.adapter.remove_asset(&s.asset);
    assert!(s.adapter.asset_config(&s.asset).is_none());
    assert!(!s.adapter.is_frozen(&s.asset));
    assert!(s.adapter.nav(&s.asset).is_none());
    assert_eq!(
        s.adapter.try_price(&s.asset),
        Err(Ok(PriceError::NotConfigured))
    );
}

#[test]
fn switching_the_chainlink_proxy_switches_the_feed() {
    let s = setup();
    s.adapter
        .set_asset(&s.asset, &config(&s, PriceMode::Chainlink));
    s.proxy.set_round(&s.feed_id, &ONE, &(START - 10));
    assert_eq!(s.adapter.price(&s.asset).value, ONE);

    // A second proxy that serves a different answer for the same feed id.
    let other_id = s.env.register(MockChainlinkProxy, ());
    let other = MockChainlinkProxyClient::new(&s.env, &other_id);
    other.set_round(&s.feed_id, &(ONE * 2), &(START - 10));
    s.adapter.set_chainlink_proxy(&other_id);

    assert_eq!(s.adapter.chainlink_proxy(), other_id);
    assert_eq!(s.adapter.price(&s.asset).value, ONE * 2);
}

#[test]
fn an_override_may_carry_an_older_as_of_than_the_nav_it_replaces() {
    // Documented in docs/price-adapter.md: the admin override skips the
    // ordering check, so a bad newest value can be replaced by a corrected
    // reading from an earlier time. The publisher's own calls stay ordered.
    let s = setup();
    s.adapter.set_asset(&s.asset, &config(&s, PriceMode::Nav));
    s.adapter.publish_nav(&s.asset, &ONE, &(START - 10));

    s.adapter
        .override_nav(&s.asset, &(ONE * 99 / 100), &(START - 500));
    let nav = s.adapter.nav(&s.asset).unwrap();
    assert_eq!((nav.value, nav.as_of), (ONE * 99 / 100, START - 500));

    // The publisher cannot go back in time the same way.
    assert_eq!(
        s.adapter.try_publish_nav(&s.asset, &ONE, &(START - 600)),
        Err(Ok(PriceError::NavOutOfOrder))
    );
}
