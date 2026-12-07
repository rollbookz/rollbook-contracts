# Design notes and trust model

## Roles

| Role | Can do |
| --- | --- |
| Admin (operator) | approve counterparties, allowlist cash and collateral assets, set the price adapter and keeper, pause new business, upgrade the contract |
| Keeper | roll repos, issue margin calls. Both parties can do the same, so the keeper is a convenience, not a gate |
| Seller | the party that sells collateral for cash and buys it back: repurchase, post or withdraw margin, request substitution |
| Buyer | the cash provider: approve or reject substitution, issue margin calls, declare default after an Event of Default |
| NAV publisher (price adapter) | publish a NAV for an asset in Nav mode, within the step and ordering limits |

Through the contract's own functions the admin cannot move a party's tokens, change an open repo's terms, or block a repurchase: pausing stops new proposals, acceptances and rolls only, and disabling an asset or revoking a counterparty affects new business only.

## Settlement: escrow instead of title transfer

A legal repo transfers title to the buyer. Here the contract holds the collateral as settlement agent, in the manner of a tri-party agent, so the return leg and close-out are enforced by code rather than by the buyer's cooperation. The consequences:

- The proposer escrows its leg at proposal. Acceptance is then a single-signer atomic swap (delivery versus payment).
- The contract never lends, rehypothecates or reuses collateral.
- The master agreement (GMRA or MRA) still governs the legal relationship. The contract implements its mechanics (exposure, margin, close-out order); the document hash anchors which text the parties signed.

If a deployment needs outright title transfer to the buyer's wallet, that is a different contract. It would give up on-chain enforcement of the return leg.

## Pricing

Collateral is valued through the price adapter, in the cash token's currency. A price is refused rather than guessed:

- **Chainlink mode:** the feed must be positive, in range, not from the future (60 s skew allowed) and no older than `max_feed_age`.
- **Nav mode:** a NAV must be present, no older than `max_nav_age`, published in order, and within `max_nav_move_bps` of the previous one per update.
- **ChainlinkWithNav:** uses the lower of the two, requires them to be within `max_deviation_bps`, and takes the older timestamp.

An asset can be frozen by the admin. Anything that needs a price (accepting, rolling, margin, close-out) fails while there is none, and the failure is explicit. Repurchase does not need a price.

## Rounding

Collateral values round down. Units a seller must deliver to cure a deficit round up. Under the margin-ratio method the required value rounds up. Interest truncates toward zero. Every rounding favours the party carrying the credit risk, and `rollbook-backend` reproduces each rule in TypeScript and cross-checks against the contract at runtime.

## Close-out

`declare_default` applies cash margin first, then collateral worth what remains owed at the adapter's price (rounded up), and returns the surplus to the seller. A remainder the collateral cannot cover is recorded as `shortfall`, an unsecured claim under the master agreement. Returning the surplus uses `try_transfer`, so a frozen or delisted seller cannot block the buyer; the surplus is recorded and collected later with `claim_close_out`.

## Known limits

- **Per-repo, not netted.** GMRA para 10 nets all transactions between two parties into one balance. The contract closes out each repo against its own collateral. The backend shows agreement-level net exposure and grouped close-out balances, but nothing nets on chain.
- **One collateral asset per repo.** Substitution replaces the asset wholesale, with the buyer's approval.
- **No partial repurchase** and no repricing of an open repo. Both are agreement amendments in practice: close and reopen.
- **Intraday accrual.** The price differential applies the GMRA's daily formula per second, so hourly rolls accrue exactly. A fixed repo that closes between whole days accrues pro rata, which differs from a day-count convention that rounds to whole days.
- **Testnet only.** The contracts have unit tests and testnet runs, and have not been audited.
