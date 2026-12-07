# Using OpenZeppelin RWA tokens as collateral

Rollbook moves tokens through the standard token interface, so Stellar Asset Contract (SAC) tokens work with no setup beyond allowlisting. [OpenZeppelin stellar-contracts RWA tokens](https://github.com/OpenZeppelin/stellar-contracts) add compliance: every transfer checks the identity of both sender and receiver. This page covers what that means for a repo.

## Why the repo contract needs an identity

The repo contract holds collateral while a repo is open (it is the settlement agent). A transfer into or out of it is a transfer to or from a holder, so the token's identity verifier checks the contract's address like any other. If the contract is not a verified holder, the first `accept_repo` against that token fails and no collateral moves.

The token issuer, not Rollbook, decides who is verified. The operator asks the issuer to verify the repo contract's address the same way it would verify any institutional holder.

## What the issuer does

For the repo contract's address (a `C...` address) the issuer:

1. deploys an identity contract owned by the Rollbook operator (the contract is not a signer, so someone must own the identity);
2. has its claim issuer sign the claims the token requires (on the test stack: topic 1 KYC and topic 2 AML, scheme 101, Ed25519, with a nonce per identity and topic starting at 0);
3. registers the identity for the repo contract's address in the identity registry, with a profile.

`scripts/testnet/onboard-rwa-holder.sh <label> <address> <owner-identity>` does all three on the test stack, and `02-deploy-rollbook.sh` runs it for the repo contract. It is the working reference, not a production tool: the test claim signer is a throwaway key.

## What the parties need

The seller and buyer are holders too, and the token checks them on every leg. A party that is not verified cannot propose or accept a repo in that token.

## Things to expect

- **Freezes.** If the issuer freezes a seller, transfers to that seller revert. A buyer's close-out is not blocked: `declare_default` tries to return the seller's surplus and, if the token refuses, records it as pending. The seller (or whoever unfreezes them) collects it later with `claim_close_out`.
- **Compliance rules.** Token-level limits (holder caps, country limits) apply to the repo contract's balance like any other holder's. Check them against the sum of collateral you expect it to hold.
- **Token wasm version.** Rollbook's tests load OpenZeppelin v0.8.0 wasm (`testdata/oz-rwa/`, built by `scripts/build-oz-rwa.sh`) rather than linking its crates, because that release depends on soroban-sdk 28 and Rollbook uses 30. Wasm built against the older SDK runs on the same network.
- **Pricing.** The token also needs a price in the price adapter (Chainlink feed, published NAV, or both) and an entry in the collateral allowlist with a minimum haircut.
