# Error codes

Both contracts fail with numbered errors, and the numbers are part of the public interface: a code is never renumbered or reused. Soroban reports them as `Error(Contract, #N)`. The Rollbook backend and desk map the number to the name below, and `GET /v1/assets` returns the adapter's name when a price is unusable. The doc comments in `errors.rs` are the source of this page.

## Repo agreement (`RepoError`)

| # | Name | Meaning |
| --- | --- | --- |
| 1 | `Unauthorized` | The caller is not allowed to perform this action. |
| 2 | `Paused` | New business is paused by the admin. |
| 3 | `CounterpartyNotApproved` | The address is not an approved counterparty. |
| 4 | `CashAssetNotEnabled` | The cash token is not enabled. |
| 5 | `CollateralNotEnabled` | The collateral token is not enabled. |
| 6 | `UnsupportedDecimals` | Token decimals above 18 are not supported. |
| 10 | `AgreementNotFound` | No master agreement has this id. |
| 11 | `AgreementNotActive` | The agreement is not active (unsigned or terminated). |
| 12 | `AgreementPartyMismatch` | The repo's parties are not the agreement's parties. |
| 13 | `InvalidAgreementTerms` | Margin deadline must be greater than zero. |
| 20 | `RepoNotFound` | No repo has this id. |
| 21 | `SameParty` | The seller and the buyer must be different addresses. |
| 22 | `InvalidAmount` | A purchase price, unit count or transfer amount is zero or negative. |
| 23 | `InvalidMargin` | The haircut or margin ratio is out of range or below the asset's floor. |
| 24 | `InvalidSchedule` | Term, notice or roll settings do not fit the repo kind. |
| 25 | `InvalidRate` | The rate is outside the allowed range. |
| 26 | `ProposalExpired` | The proposal has expired. |
| 30 | `InvalidStatus` | The repo is not in the state this action needs. |
| 31 | `NotMatured` | The repurchase date has not been reached. |
| 32 | `WrongKind` | This repo kind does not support the action. |
| 33 | `RollingStopped` | Rolling has been stopped or the roll limit reached. |
| 34 | `InsufficientCollateral` | The collateral does not cover the purchase price after the haircut. |
| 40 | `NoMarginDeficit` | No margin deficit above the minimum transfer amount. |
| 41 | `MarginCallOutstanding` | A margin call is already outstanding. |
| 42 | `WithdrawalTooLarge` | The withdrawal would leave the repo under-collateralised. |
| 43 | `MarginCallOverdue` | A margin call is overdue; it must be met (or acted on) first. |
| 50 | `SubstitutionPending` | A substitution request is already waiting for approval. |
| 51 | `NoSubstitutionPending` | There is no substitution request to approve or cancel. |
| 52 | `SameCollateral` | The new collateral must be a different asset. |
| 60 | `NotInDefault` | No Event of Default the buyer can act on. |
| 61 | `NothingToClaim` | Nothing is pending for the seller to claim. |
| 70 | `PriceUnavailable` | The price adapter refused to price the collateral. |
| 71 | `CurrencyMismatch` | The collateral price is quoted in a different currency from the cash. |
| 72 | `Overflow` | An amount overflowed. |

Groups: 1–6 access and setup, 10–13 master agreements, 20–26 repo terms, 30–34 lifecycle, 40–43 margin, 50–52 substitution, 60–61 default, 70–72 valuation.

The adapter's own errors do not reach the repo contract's callers: any refusal by the adapter becomes `PriceUnavailable` (70), so a failed price lookup inside a repo call reads `#70`. To see the adapter's reason, call `check(asset)` on the price adapter.

## Price adapter (`PriceError`)

| # | Name | Meaning |
| --- | --- | --- |
| 1 | `NotConfigured` | No configuration exists for this asset. |
| 2 | `AssetFrozen` | The admin has frozen this asset's price (circuit breaker). |
| 3 | `InvalidConfig` | The configuration is missing a field its mode needs, or has a bad value. |
| 4 | `FeedUnavailable` | The Chainlink proxy call failed (no data, feed frozen, bad decimals...). |
| 5 | `FeedNonPositive` | Chainlink returned zero or a negative answer. |
| 6 | `FeedOutOfRange` | Chainlink's answer does not fit in an i128 at 18 decimals. |
| 7 | `FeedStale` | Chainlink's observation is older than `max_feed_age`. |
| 8 | `FeedFromFuture` | Chainlink's observation time is ahead of the ledger clock. |
| 9 | `NavMissing` | No NAV has been published for this asset yet. |
| 10 | `NavStale` | The latest NAV is older than `max_nav_age`. |
| 11 | `DeviationTooHigh` | Chainlink and NAV disagree by more than `max_deviation_bps`. |
| 12 | `NavNonPositive` | A published NAV must be greater than zero. |
| 13 | `NavOutOfOrder` | A NAV's `as_of` must be later than the previous one's. |
| 14 | `NavFromFuture` | A NAV's `as_of` is ahead of the ledger clock. |
| 15 | `NavMoveTooLarge` | The NAV moved more than `max_nav_move_bps` since the previous value. |
| 16 | `NavNotUsed` | This asset's mode does not use a NAV publisher. |

## Adding an error

Add new codes at the end of a group's range or in a new range; never renumber. Update this page in the same pull request, and the backend's `PRICE_ERRORS` map if the adapter changed.
