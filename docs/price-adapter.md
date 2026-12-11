# Price adapter

The adapter turns Chainlink feeds and published NAVs into one validated price per asset. The repo contract calls it to value collateral, and **treats any refusal as "no price"** (`PriceUnavailable`, #70): margin calls, rolls and close-outs stop rather than run on a price the adapter would not vouch for. To see why a price is refused, call `check(asset)`.

Every price has 18 decimals and a quote currency (`USD`). `1.00` is `1_000_000_000_000_000_000`. The repo contract refuses to value collateral quoted in a different currency from the cash (`CurrencyMismatch`, #71).

## Modes

| Mode | Source | Use for |
| --- | --- | --- |
| `Chainlink` | the Chainlink Data Feeds proxy, by feed id | a token with a Chainlink feed |
| `Nav` | the NAV pushed by the asset's one authorised publisher | a fund share priced by its administrator, such as a tokenized money-market fund |
| `ChainlinkWithNav` | both. They must agree within `max_deviation_bps`, and the **lower** is used | a fund share with a feed, where the NAV is a cross-check |

Using the lower value is the conservative choice when valuing collateral.

## Configuration

Set per asset by the admin with `set_asset`. Invalid combinations are refused with `InvalidConfig` (#3) so a configuration says what it does.

| Field | Meaning | Rule |
| --- | --- | --- |
| `mode` | see above | |
| `quote` | the currency the price is quoted in | |
| `feed_id` | Chainlink data id | required for `Chainlink` and `ChainlinkWithNav` |
| `nav_publisher` | the only address that may publish this asset's NAV | required for `Nav` and `ChainlinkWithNav`; **refused** on `Chainlink` |
| `max_feed_age` | oldest acceptable Chainlink observation, seconds | must be above 0 when a feed is used. At least the feed's heartbeat (about 24 hours on the current Stellar feeds) |
| `max_nav_age` | oldest acceptable NAV, seconds | must be above 0 when a NAV is used. For example 26 hours for a daily NAV |
| `max_deviation_bps` | largest gap between feed and NAV, as basis points of the lower value | `ChainlinkWithNav` only; above 0 and below 10,000 |
| `max_nav_move_bps` | largest move from one published NAV to the next | below 10,000; 0 turns the limit off |

## Guards, in order

`price` returns the first guard that fails, so the reported error is stable.

1. **Configured**: `NotConfigured` (#1)
2. **Frozen**: `AssetFrozen` (#2). The admin's circuit breaker, `set_frozen`
3. **Feed**: `FeedUnavailable` (#4) if the proxy call fails, `FeedNonPositive` (#5) for a zero or negative answer, `FeedOutOfRange` (#6) if the answer does not fit in an `i128`, `FeedStale` (#7) if older than `max_feed_age`, `FeedFromFuture` (#8) if ahead of the ledger clock by more than 60 seconds
4. **NAV**: `NavMissing` (#9) if none was ever published, `NavStale` (#10) if older than `max_nav_age`, `NavFromFuture` (#14)
5. **Agreement** (`ChainlinkWithNav`): `DeviationTooHigh` (#11)

Ages are measured from the observation's own time (the NAV's `as_of`), not from when it was written to the chain.

## Publishing a NAV

`publish_nav(asset, value, as_of)` is callable only by the asset's configured publisher, and refuses:

- a value that is not positive: `NavNonPositive` (#12)
- an `as_of` that is not later than the previous one: `NavOutOfOrder` (#13)
- an `as_of` more than 60 seconds ahead of the ledger: `NavFromFuture` (#14)
- a move larger than `max_nav_move_bps` from the previous value: `NavMoveTooLarge` (#15). This limits what a compromised publisher key can do in one call
- an asset whose mode has no publisher: `NavNotUsed` (#16)

## The admin override

`override_nav` lets the admin post a legitimate move larger than the step limit, or correct a bad value. It still requires a positive value and an `as_of` not in the future, but it skips the step limit **and the ordering check**, so an override can carry an older `as_of` than the NAV it replaces. After an override, the step limit applies from the overridden value, so the publisher continues from where the admin put it.

## Operating it

- A NAV that is not republished goes stale and the asset has no price. For a daily NAV, publish at least once per `max_nav_age`.
- On testnet the test NAV is a fixed 1.00; `scripts/testnet/publish-test-nav.sh` publishes it, or the backend keeper does when `ROLLBOOK_PUBLISH_TEST_NAV` is on. See [scripts/testnet](../scripts/testnet/README.md).
- `remove_asset` deletes an asset's configuration, freeze flag and NAV history.
- The admin can change the Chainlink proxy with `set_chainlink_proxy`; every Chainlink-priced asset reads from the new one immediately.
