# rollbook-contracts

Soroban smart contracts for **Rollbook**, an open-source repo and collateral engine for tokenized funds on Stellar.

A repo is a short-term loan of cash against securities, with ownership of the securities transferred for the life of the trade. Rollbook lets two approved counterparties run that trade on chain:

- cash and collateral swap in one atomic step at the start and at the end (delivery versus payment);
- haircuts, margin calls and substitution follow the GMRA 2011 and the SIFMA MRA;
- a default closes out against the collateral at a guarded oracle price.

Rollbook is a component, not a venue. A trading venue, a fund, a transfer agent or a bank can deploy these contracts under its own admin key, approve its own counterparties and connect its own price sources.

Part of the [rollbookz](https://github.com/rollbookz) project:

| Repo | What it is |
| --- | --- |
| **rollbook-contracts** (this repo) | Soroban contracts: repo agreement and price adapter |
| [rollbook-backend](https://github.com/rollbookz/rollbook-backend) | Valuation and margin engine, roll keeper, margin-call notices, legal-agreement registry, REST API and webhooks |
| [rollbook-frontend](https://github.com/rollbookz/rollbook-frontend) | Trading desk: propose and accept repos, track positions, exposure and margin |

> **Status:** testnet MVP. Not audited. Do not use with real assets.

## Why

- Repo is one of the largest funding markets. ICMA's survey of the European repo market counted **EUR 13,651.1 billion** outstanding on 10 December 2025 ([ICMA survey no. 50](https://www.icmagroup.org/News/news-in-brief/icmas-50th-european-repo-market-survey-market-growth-continues-reaching-eur-13-7-trillion/)).
- Tokenized repo already runs on Stellar, but only inside proprietary platforms:
  - Ascend Markets and M1X Global closed a repo on Stellar mainnet with USDM1 (tokenized sovereign bond) collateral. It was rolled hourly, 72 times, from 16 to 19 October 2026. It used Stellar Asset Contract tokens for both legs, Chainlink's USDC data feed plus USDM1's published par redemption schedule as the price inputs, and a 2% haircut ([Securities Finance Times](https://www.securitiesfinancetimes.com/securitieslendingnews/repoarticle.php?article_id=229094); [Stellar Meridian 2026 briefing](https://stellar.org/blog/foundation-news/meridian-2026-institutional-briefing)).
  - At Meridian 2026, Ownera, U.S. Bank and State Street Investment Management demonstrated on stage a two-hour repo against tokenized money market funds. State Street noted that money market funds "have not traditionally been posted as collateral" (same briefing).
- Those stacks are closed. Rollbook is the open, reusable version of the same building block.
- Chainlink Data Feeds are live on Stellar. Price inputs to collateral systems are an attack surface, so the price adapter refuses a price whenever its guards fail, instead of falling back to a single source.

## Contracts

```
contracts/
├── price-adapter/    one validated price per collateral asset
└── repo-agreement/   master agreements, repos, margin, substitution, rolls, close-out
```

### price-adapter

Each collateral asset uses one of three modes.

| Mode | Source | Use |
| --- | --- | --- |
| `Chainlink` | Chainlink Data Feeds proxy, `latest_round(data_id, 18)` | Assets with a Chainlink feed |
| `Nav` | NAV pushed by the asset's authorised publisher (fund administrator or transfer agent) | Fund shares priced at NAV |
| `ChainlinkWithNav` | Both. They must agree within `max_deviation_bps`; the lower value is used | Fund shares with a Chainlink NAV or market feed |

Guards, all per asset:

- maximum age per source;
- positive answers only;
- no timestamps more than 60 seconds ahead of the ledger;
- a deviation band between the two sources;
- a maximum NAV move per update, so a stolen publisher key cannot post an absurd value (the admin can override a legitimate large move);
- an admin freeze switch (circuit breaker).

A failed guard returns a typed `PriceError`. `check(asset)` is a read-only diagnostic: it shows each source's raw reading and the error code.

The Chainlink interface comes from [smartcontractkit/chainlink-stellar](https://github.com/smartcontractkit/chainlink-stellar) and the [Chainlink docs](https://docs.chain.link/data-feeds/stellar). Every feed is served by one proxy and selected by a 32-byte `data_id`.

### repo-agreement

**Master agreements.** One party proposes a GMRA 2011 or MRA 1996 agreement and the other signs it on chain. The agreement records:

- the SHA-256 of the executed document (the PDF stays off chain);
- the margin deadline (the GMRA Annex I minimum period);
- the repurchase grace period.

Repos can only be traded between the two parties of an active agreement.

**Approved counterparties only.** The admin keeps allowlists of counterparties (name and LEI), cash tokens (with their currency) and collateral tokens (with a minimum haircut each).

**Lifecycle**

```
propose_repo ──► accept_repo ──► (margin, substitution, rolls) ──► repurchase
   escrow the        both legs settle                               cash to buyer and
   proposer's leg    atomically (DvP)                               collateral to seller,
                                                                    atomically
                                                     └──► declare_default ──► close-out
```

1. **Propose.** The proposer escrows its own leg: the seller's collateral or the buyer's cash.
2. **Accept.** The other party accepts. In the same transaction the contract checks initial margin at a live price, pays the seller and takes the collateral. Collateral is then held by the contract as settlement agent for the buyer, which is how the return leg and close-out are enforced on chain.
3. **Close.** The seller pays the repurchase price (cash margin is applied first) and receives the collateral back, atomically.

**Repo kinds**

| Kind | Ends | Notes |
| --- | --- | --- |
| `Fixed` | At the repurchase date | `early_termination` lets the seller close earlier |
| `Open` | When either party calls `demand_termination`, after the agreed notice period | The seller can close at any time |
| `Rolling` | Never, until either party calls `stop_rolling` or `max_rolls` is reached | At each term end the keeper (or a party) calls `roll`: the accrued price differential is added to the purchase price, the position is revalued, and a margin call opens if it is short |

**Pricing.** Repurchase price = purchase price + price differential. The differential accrues per second on Act/360 or Act/365, which is the GMRA's daily accrual extended to intraday repos. Negative rates are supported.

**Margin**

| GMRA 2011 / MRA term | Contract |
| --- | --- |
| Transaction Exposure, option (A): `E = R × MR − MV` (capped at R) | `MarginMethod::MarginRatio`, `margin_bps` = margin ratio (MRA "Buyer's Margin Percentage") |
| Transaction Exposure, option (B): `E = R − MV × (1 − H)` | `MarginMethod::Haircut`, `margin_bps` = haircut |
| Net Margin offsets exposure (para 4(c)) | cash margin held is subtracted from exposure |
| Margin Transfer within the minimum period (para 4(a), 4(g)) | `issue_margin_call` (buyer or keeper), deadline from the agreement; `post_margin` / `post_cash_margin` |
| Minimum transfer amount | `min_transfer`: smaller deficits do not trigger a call |
| Return of excess margin | `withdraw_excess`, only while fully collateralised and with no call outstanding |

**Substitution (GMRA para 8, MRA para 9).** The seller escrows new collateral with `request_substitution`. The buyer agrees with `approve_substitution`, which swaps old for new atomically if the new collateral fully covers the repurchase price. Either side can cancel.

**Events of Default (GMRA para 10).** Two defaults can be detected on chain:

- failure to repurchase by the repurchase date plus grace;
- failure to meet a margin call by its deadline while still short.

The buyer then calls `declare_default`, and the close-out runs:

1. Cash margin is applied first.
2. The buyer receives collateral worth the remaining amount owed at the adapter's price (rounded up in its favour).
3. The seller gets back whatever is left.
4. Any uncovered amount is recorded as `shortfall`, an unsecured claim under the master agreement.

If the seller's surplus cannot be delivered (for example, the issuer froze the seller), it stays claimable through `claim_close_out`, so a frozen seller cannot block the buyer.

Rounding always favours the party bearing credit risk. Every action that relies on a price stops if the adapter refuses one.

### Token compatibility

All transfers go through the standard token interface, so Rollbook works with:

- **Stellar Asset Contract (SAC) tokens**, for classic assets and XLM;
- **OpenZeppelin [stellar-contracts](https://github.com/OpenZeppelin/stellar-contracts) RWA tokens** (ERC-3643 style).

An RWA token checks the identity of both sides of every transfer. The token issuer must therefore register the Rollbook contract as a verified holder before it can hold that token as collateral. `src/test/rwa.rs` runs OpenZeppelin's own token and compliance wasm (v0.8.0) to show that:

1. the transfer is refused until the issuer verifies the Rollbook contract;
2. the full lifecycle works once it is verified;
3. an issuer freeze on the seller cannot block the buyer's close-out.

## Testnet deployment

Deployed on 2026-12-06 with Stellar CLI 30.0.1. Machine-readable addresses are in [`deployments/testnet.json`](deployments/testnet.json).

**Rollbook contracts**

| Contract | Address | Wasm SHA-256 |
| --- | --- | --- |
| Repo agreement | [`CD27NQVMFMGSBYJ3VDMUNYF6CYPOSBAAB7BHUY5MONYS64PZXGFLKDIK`](https://stellar.expert/explorer/testnet/contract/CD27NQVMFMGSBYJ3VDMUNYF6CYPOSBAAB7BHUY5MONYS64PZXGFLKDIK) | `361a3036…4271c805` |
| Price adapter | [`CCEYVKONES4YN2XFVSIFUWKN6G5NU7ZZLHYCXZMXC52ZZIPBMMNJDXDL`](https://stellar.expert/explorer/testnet/contract/CCEYVKONES4YN2XFVSIFUWKN6G5NU7ZZLHYCXZMXC52ZZIPBMMNJDXDL) | `ef79f798…92389e4012` |
| Chainlink Data Feeds proxy (Chainlink's) | `CBUF6IADAWPWIDWRTHJNINKXHG2UTIQ6TU2F2HRAXWAI7OT3KJPKK6O4` | |

<a id="testnet-test-assets"></a>
**Test assets.** These are TEST assets with no value and no underlying. The test NAV is a fixed 1.00 USD, published by a Rollbook test key.

| Asset | Type | Address | Price source |
| --- | --- | --- | --- |
| `TESTUSD` | Classic asset + SAC (cash leg) | `CASIC6ITHIXV7SK6IZSBDL4PWJPM4BJ7EB3XCDW3L4UR5LMJMEIUAGOD` | — |
| `TESTMMF` | Classic asset + SAC (test money-market-fund share) | `CA2CHXJE6RA6B2JF2VXNXVKVYPUZZHR7SJE47CKSJSKEBL4HJFQOBNBJ` | NAV (test value) |
| `TESTRWA` "Rollbook Test Fund Share (TEST ONLY)" | OpenZeppelin RWA token | `CBF2VUC735P3Y5D4OZTM5MIO2XHCCOXRLWT4MKVDNRMFN7LR2NYHXIJ6` | NAV (test value) |
| XLM | Native SAC | `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC` | Chainlink XLM/USD (`017be2f5…`) |

**OpenZeppelin RWA identity stack for TESTRWA**

| Contract | Address |
| --- | --- |
| Claim topics and issuers (topic 1 = KYC, 2 = AML) | `CD5D4E5F3OFHZ3KEUJ5WNMWFSETMFEWV5VM7ZMBTJS33ZZM2VAU7WR2Z` |
| Claim issuer | `CBV3ETIC6V2KXRHKL62ZUPL57NGSELHHTOX2GW7R5UV2C5MN3YWI42AC` |
| Identity registry storage | `CD7GGGFVKJRN3CYG2JMWYYHKK5AI3MJCCAT42CMB66JJ4TNKFQ3GPBCY` |
| Identity verifier | `CCSSGHQYPY2COIZYZ2HM726VNV76PTPUAC6COGEV4XMUJOTVRR3XUJH7` |
| Compliance | `CCSMOGTDQQDFZSHGRN72YMOJIXP2F7NOMFTBO3BBJLWGDQTSMSQBNE7I` |
| Identity of the repo-agreement contract | `CA4WSVJCXXL4LEIH7XWMTXLRXFCMBGVGOOE4D4IF2I6GMY6ALY3K3YVK` |

**Seed trades** between the two test counterparties, under master agreement #1:

- **Agreement #1** is a GMRA 2011. Its hash is the SHA-256 of ICMA's published GMRA 2011 text (`621f1089…f5641562`), because no executed agreement exists between test accounts.
- **Confirmations.** Each repo's confirmation is the terms JSON in [`deployments/confirmations/`](deployments/confirmations), and its SHA-256 is the on-chain `confirmation_hash`.

| Repo | Kind | Cash | Collateral | Margin |
| --- | --- | --- | --- | --- |
| #1 | Rolling, hourly | 100,000 TESTUSD at 4.00% | 103,000 TESTMMF (SAC) | 2% haircut |
| #2 | Fixed, 7 days, proposed by the cash side | 50,000 TESTUSD at 4.25% | 52,000 TESTRWA (OpenZeppelin RWA) | 2% haircut |
| #3 | Open, 1-day notice | 100 TESTUSD at 5.00% | 1,200 XLM (Chainlink price) | 120% margin ratio |

Test identities (all created for Rollbook only):

| Role | Account |
| --- | --- |
| Admin (deployer) | `GD2Q52EIOA7TNYXPCEXUQVCTBGUT4YSCG4ARD5PGDPBBRGEOJRC774G3` |
| Keeper | `GBWDL6HAIJQHP362GBZ76EZHWPSSBE6WJSVSSGLO5336XA5XBAY6KIUC` |
| NAV publisher | `GCEMT3CIMKTZKKNCDY2BSB3IEZAQQAGBEIGDELGJAG6R6T24CLCYGJF3` |
| Test asset issuer | `GABGGWV4XYBEOETD3VUIA5ZT5YBGBE5PJG25GJ74BCHPVOII2FJSJY6Q` |
| RWA admin | `GCAVQRBDJBF3F3RCXXRDQQXOFERAGJQTP465OM54IRB27TBPYZNJI2ZX` |
| Test seller (dealer) | `GDMZ2ALYEJPO5SY6TBMSBLF7BCEFY7Z3XMVRSR6VMI3SRTAIL6NQZQ2K` |
| Test buyer (cash investor) | `GBRP7CYDHWJ4PTOOBSIBQ44UKUGNWZFGICU6V33YZMVIWSVDLBMK3K2W` |

## Reference

- [Design notes](docs/design.md): roles, escrow settlement, pricing guards, known limits
- [Price adapter](docs/price-adapter.md): modes, configuration, guards and the admin override
- [Repo lifecycle](docs/lifecycle.md): statuses, who may make each move, when default applies
- [Events](docs/events.md): every event with its topics and data
- [Error codes](docs/errors.md): every `RepoError` and `PriceError` number
- [Margin call walkthrough](docs/margin-call-walkthrough.md): a real margin call on testnet, transaction by transaction
- [Integrating RWA tokens](docs/integrating-rwa-tokens.md): onboarding the repo contract as a verified token holder

## Build and test

Requirements:

- Rust stable with the `wasm32v1-none` target (`rustup target add wasm32v1-none`);
- [Stellar CLI](https://github.com/stellar/stellar-cli/releases) **30.0.1 or later**. soroban-sdk 30 refuses to build wasm with an older CLI.

```bash
cargo test                # 66 unit tests, including the OpenZeppelin RWA scenarios
stellar contract build    # wasm in target/wasm32v1-none/release/
```

The OpenZeppelin RWA test wasm in `testdata/oz-rwa/` is built from `OpenZeppelin/stellar-contracts` tag `v0.8.0` by `scripts/build-oz-rwa.sh`. Checksums are in `SHA256SUMS`.

## Deploy your own (testnet)

The scripts expect `rollbook-*` identities in the Stellar CLI keystore. Create each one fresh: `stellar keys generate rollbook-<role> --network testnet --fund`. Then run:

```bash
export STELLAR=stellar            # a Stellar CLI 30.0.1+ binary
./scripts/testnet/01-test-assets.sh      # TEST assets and the OpenZeppelin RWA stack
./scripts/testnet/02-deploy-rollbook.sh  # deploy and configure the contracts
./scripts/testnet/03-seed-trades.sh      # master agreement and three test repos
```

Each script records what it creates in `deployments/testnet.json` and skips steps already done. The claim-signing key for the test identity stack is generated with `openssl rand` and stored outside the repo (`../.secrets` by default; override with `ROLLBOOK_SECRETS_DIR`). The test NAVs must be re-published at least every 26 hours: `./scripts/testnet/publish-test-nav.sh`, or let the backend keeper do it.

## Limits of the MVP

- **No reuse of collateral.** The contract holds collateral as settlement agent, so the buyer cannot reuse (rehypothecate) it during the trade.
- **Close-out is per transaction.** GMRA para 10 nets all transactions into one balance. The contract enforces each repo against its own collateral; the backend aggregates close-outs and exposures per counterparty pair.
- **Income (manufactured payments, GMRA para 5) is not handled on chain.** Accumulating fund shares pay none; for distributing assets, income is settled under the agreement.
- **Single currency per repo.** Collateral prices must be quoted in the cash token's currency.
- **Off-chain Events of Default** (insolvency, misrepresentation) are handled under the legal agreement, not by the contract.
- **Trust assumptions.** The admin controls allowlists, the price adapter address and upgrades. The NAV publisher controls NAV within the step limit.

## Licence

Apache-2.0. See [LICENSE](LICENSE).

## Verify the deployment

`./scripts/testnet/verify-deployment.sh` fetches each deployed contract's wasm from testnet and compares its SHA-256 with the hash recorded in `deployments/testnet.json`. It exits non-zero on any mismatch, so it also detects an unrecorded upgrade.

## Upgrade the deployment

`./scripts/testnet/05-upgrade.sh` builds this checkout, uploads each wasm, calls the admin-only `upgrade` on both contracts (addresses and storage stay the same), records the new hashes in `deployments/testnet.json`, then runs the verification above. Both contracts expose `version()`, which returns the crate version they were built from. Only upgrade to code whose storage layout matches what is deployed.

The testnet contracts were upgraded to 0.2.0 on 2026-12-07; open repos and agreements carried over unchanged.
