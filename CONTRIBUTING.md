# Contributing to rollbook-contracts

Thanks for helping. This repo holds Rollbook's Soroban contracts: the repo agreement and the price adapter. The backend and the desk live in [rollbook-backend](https://github.com/rollbookz/rollbook-backend) and [rollbook-frontend](https://github.com/rollbookz/rollbook-frontend).

## Picking up an issue

- Comment on the issue to claim it before you start, so two people do not do the same work.
- Each issue lists the files involved and its acceptance criteria. If something is unclear, ask on the issue before writing code.
- Keep a pull request to one issue. Work that spans repos is split into one linked issue per repo.

## Setup

- Rust stable with the `wasm32v1-none` target: `rustup target add wasm32v1-none`
- [Stellar CLI](https://github.com/stellar/stellar-cli/releases) 30.0.1 or later (soroban-sdk 30 will not build wasm with an older CLI)

```sh
cargo fmt --all --check                     # run `cargo fmt` to fix
cargo test                                  # unit tests, including OpenZeppelin RWA token wasm
cargo clippy --all-targets -- -D warnings   # must be clean
stellar contract build                      # wasm in target/wasm32v1-none/release/
```

## What a good pull request looks like

- **Tests.** Every behaviour change comes with a test in `contracts/*/src/test*`. Tests that touch money should check balances on every side, not just the return value.
- **Snapshots.** Soroban writes a JSON snapshot per test under `test_snapshots/`. Commit new and changed snapshots with the test.
- **Comments.** Explain the why in plain language, and name the GMRA or MRA paragraph a rule comes from. Readers include people learning Rust and people who know repo but not Soroban.
- **Rounding.** Collateral values round down and units owed round up, in favour of the party carrying credit risk. If you touch `math.rs`, the TypeScript engine in rollbook-backend must change in the same way: open a linked issue there.
- **Storage layout.** Do not change the shape of stored types without saying so in the pull request: deployed contracts are upgraded in place and keep their storage.
- **Errors.** Add new error codes at the end of a range; never renumber an existing one, because clients map codes to names.
- **Commits.** One-line messages in the imperative ("Add …", "Fix …").

## Testnet

The deploy and scenario scripts in `scripts/testnet/` sign with local `rollbook-*` Stellar CLI identities. You do not need them to contribute; maintainers run upgrades and testnet scenarios. Never commit keys or secrets.

## License

By contributing you agree that your contribution is licensed under Apache-2.0, the license of this repository.
