# Security policy

Rollbook's contracts run on Stellar **testnet** only. They have unit tests and testnet runs, and have **not been audited**. Do not use them with real assets.

## Reporting a vulnerability

Please report privately through GitHub's [private vulnerability reporting](https://github.com/rollbookz/rollbook-contracts/security/advisories/new) rather than in a public issue. Include the affected function, the steps or a failing test, and what an attacker could gain.

We will acknowledge the report, keep you updated while we fix it, and credit you in the advisory unless you ask us not to.

## Scope

In scope: the repo agreement and price adapter contracts in this repository, and the testnet scripts' handling of keys.

Out of scope: the test assets (TESTUSD, TESTMMF, TESTRWA have no value), the OpenZeppelin RWA wasm under `testdata/` (report to OpenZeppelin), and Chainlink feeds.

## Known trust assumptions

These are documented design choices, not vulnerabilities (see [docs/design.md](docs/design.md)):

- The admin key can upgrade both contracts.
- The NAV publisher sets the price of NAV-priced assets, within the configured staleness and step limits.
- The keeper role adds no power the parties do not already have.
