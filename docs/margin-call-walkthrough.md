# Margin call walkthrough (testnet)

A real margin call on the rolling TESTMMF repo (repo #1), run on 2026-12-07 by `scripts/testnet/04-margin-scenario.sh`. TESTMMF is a test asset with no underlying fund, so the NAV moves are test inputs, not market data.

Repo #1: 100,000 TESTUSD at 4%, against 103,000 TESTMMF with a 2% haircut and a 100 TESTUSD minimum transfer amount.

| Step | What happened | Transaction |
| --- | --- | --- |
| 1 | NAV published at 1.00. Exposure is -926.45 TESTUSD: the seller has excess collateral. | [af39557c…](https://stellar.expert/explorer/testnet/tx/af39557c48dacc7660f45c0df25f3c8db03a4f5ffed294b8fff61d537c43d934) |
| 2 | NAV falls 2% to 0.98, the most the adapter allows in one update. Collateral is worth 100,940 TESTUSD, 98,921.20 after the haircut, so the buyer is short by 1,092.35 TESTUSD (`exposure`). Curing it takes 1,137.39 TESTMMF (`units_to_cure`). | [cf23c15d…](https://stellar.expert/explorer/testnet/tx/cf23c15db817d3be5d49515015ae4c0ff5fbcf915d7e092c788ee8ced1cb707d) |
| 3 | The keeper account issues the margin call for 1,092.3485085 TESTUSD with a one-hour deadline (the agreement's `margin_deadline_secs`). | [e8481629…](https://stellar.expert/explorer/testnet/tx/e84816294d9e6484c9d99bf9d6a0150cdbb4d0016569f6bae340530da4bd1fdb) |
| 4 | The seller posts 1,148.76 TESTMMF (1% over the quote, so rounding cannot leave a sliver open). The contract values the new position, finds the deficit cleared, and emits `MarginPosted` and `MarginCallMet` in the same transaction. | [4d389cd6…](https://stellar.expert/explorer/testnet/tx/4d389cd679de90c8f07ad086539e00bdad855402050e89eae641a9afb9fdd497) |
| 5 | NAV recovers to 1.00 in two steps (0.98 to 1.00 is a 2.04% move, over the 2% limit, so the adapter rejects it). The seller withdraws the excess; the contract allows it only because the repo stays fully collateralised afterwards. | [44387eb6…](https://stellar.expert/explorer/testnet/tx/44387eb6b459718e3e5b42f84916174fb4199f649542671fd1857689bd805992) |

## What this shows

- The deficit follows GMRA 2011 Transaction Exposure option (B): `E = R - MV x (1 - H)`.
- A call is only issued above the minimum transfer amount, and is met when value delivered reaches the amount called, or when the remaining deficit is within the minimum transfer amount.
- The price guards work as designed. The first run of the script failed with `#70` (price unavailable) because the test NAV, published the day before, was past its 26-hour staleness limit. The script now refreshes it first.
- The backend keeper does the same job automatically: it values each repo, issues the call when exposure exceeds the minimum transfer amount, and clears it with `refresh_margin_call` once the deficit is gone.

## Run it

```sh
PATH=$PWD/../.tools/bin:$PATH ./scripts/testnet/04-margin-scenario.sh
```

It needs the `rollbook-*` identities from the deploy scripts. It leaves the repo as it found it.
