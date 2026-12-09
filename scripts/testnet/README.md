# Testnet scripts

These scripts build, deploy and exercise the contracts on Stellar **testnet**. You do not need them to contribute: unit tests run without a network, and maintainers run the deployment. They are here so the deployment recorded in [`deployments/testnet.json`](../../deployments/testnet.json) can be reproduced and checked.

## Prerequisites

- Stellar CLI 30.0.1 or later (`lib.sh` refuses older ones). Set `STELLAR=/path/to/stellar` if it is not on `PATH`.
- `jq` and `openssl`.
- Funded testnet identities named `rollbook-*` in the Stellar CLI keystore. The scripts do not create them: each script's header lists the ones it uses (for example `rollbook-deployer`, `rollbook-keeper`, `rollbook-nav-publisher`, `rollbook-seller`). Create one with `stellar keys generate rollbook-<name> --network testnet --fund`. Use fresh keys; never reuse a key from another project.
- Secrets stay outside the repository, in `ROLLBOOK_SECRETS_DIR` (default `../.secrets`).

## Order

| Script | Does | Run |
| --- | --- | --- |
| `01-test-assets.sh` | creates the test assets: TESTUSD (cash), TESTMMF and TESTRWA (collateral). None has value or an underlying fund | once |
| `02-deploy-rollbook.sh` | builds and deploys the price adapter and the repo agreement, then configures them for the test assets | once |
| `03-seed-trades.sh` | opens a master agreement and one repo of each kind between the two test counterparties, so there are live positions | once |
| `04-margin-scenario.sh` | runs a real margin call on the rolling repo: the NAV falls, the call is issued, met, and the excess withdrawn. Walked through in [margin-call-walkthrough.md](../../docs/margin-call-walkthrough.md) | any time |
| `05-upgrade.sh` | upgrades both deployed contracts in place to this checkout's code, keeping addresses and storage | when the code changes |
| `publish-test-nav.sh` | publishes the fixed test NAV (1.00) for TESTMMF and TESTRWA | at least every 26 hours, or let the backend keeper do it |
| `onboard-rwa-holder.sh` | gives an account a verified identity so the TESTRWA token lets it hold shares | for each new holder, including the repo contract |
| `verify-deployment.sh` | fetches each deployed wasm and compares its SHA-256 with the recorded hash. Exits non-zero on a mismatch | any time, read-only |

`lib.sh` holds the shared helpers and is sourced, never run.

## Things worth knowing

- **The test NAV is not market data.** It is a fixed input so that margin and close-out logic can run through the NAV price path. The adapter limits one update to a 2% move and a price older than its `max_nav_age` is refused with `NavStale`.
- **Upgrades keep storage.** `05-upgrade.sh` swaps the code and leaves every stored entry as it is, so only upgrade to code with a compatible storage layout. It skips a contract whose code is already current.
- **State is recorded in `deployments/testnet.json`**: contract ids, wasm hashes, and each trade's transaction. Confirmations for the seeded trades are in `deployments/confirmations/`; each file's SHA-256 is the on-chain `confirmation_hash`.
