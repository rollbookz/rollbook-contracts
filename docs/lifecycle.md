# Repo lifecycle

A repo has one of five statuses (`RepoStatus`). This page shows how it moves between them, who may make each move, and what a move does to the tokens. Names in `code` are contract functions; error names are in [errors.md](errors.md).

```mermaid
stateDiagram-v2
    [*] --> Proposed: propose_repo
    Proposed --> Active: accept_repo
    Proposed --> Cancelled: cancel_repo
    Active --> Closed: repurchase
    Active --> Defaulted: declare_default
    Closed --> [*]
    Cancelled --> [*]
    Defaulted --> [*]
```

`Closed`, `Cancelled` and `Defaulted` are final. Nothing reopens a repo.

## Moves

| From | Call | Who | Effect on tokens |
| --- | --- | --- | --- |
| none | `propose_repo` | the seller or the buyer, who must be a party to a signed agreement | the proposer's leg goes into escrow: the seller's collateral, or the buyer's cash |
| `Proposed` | `accept_repo` | the other party, before `expires_at` | both legs settle in one transaction (delivery versus payment): cash reaches the seller, collateral is held by the contract for the buyer. If either transfer fails, neither happens |
| `Proposed` | `cancel_repo` | the proposer | the escrowed leg is returned |
| `Active` | `repurchase` | the seller | the seller pays the repurchase price (cash margin applied first) and gets the collateral back |
| `Active` | `declare_default` | the buyer, when an Event of Default exists | the buyer is paid out of the collateral, the seller gets any surplus, any shortfall is recorded as a claim |

A proposal that is never accepted simply expires: `accept_repo` then fails with `ProposalExpired`, and the proposer calls `cancel_repo` to take the escrow back.

`propose_repo` and `accept_repo` stop while the contract is paused. `repurchase`, margin and `declare_default` keep working, so open positions can always be unwound.

## While a repo is Active

These change the position but not its status:

| Call | Who | Effect |
| --- | --- | --- |
| `issue_margin_call` | the buyer or the keeper | opens a margin call when the exposure exceeds the minimum transfer amount |
| `post_margin`, `post_cash_margin` | the seller | adds collateral or cash margin against an open call |
| `refresh_margin_call` | anyone | clears a call whose deficit has gone |
| `withdraw_excess` | the seller | takes back margin the position no longer needs |
| `request_substitution`, `approve_substitution`, `cancel_substitution` | the seller requests, the buyer approves, either cancels | swaps the collateral asset |
| `roll` | the keeper or a party | rolling repos only: starts the next term and adds the accrued interest to the principal. No tokens move |
| `stop_rolling` | a party | rolling repos only: the repo ends at the current repurchase date |
| `demand_termination` | a party | open repos only: sets the repurchase date to now plus the notice period |

## When the buyer can declare default

`declare_default` needs one of two Events of Default (`default_reason` tells you which, or `None`):

- **`RepurchaseFailure`**: the final repurchase date plus the agreement's grace period has passed and the seller has not repurchased. A rolling repo that has not been stopped has no final date: it rolls on instead.
- **`MarginFailure`**: a margin call is past its deadline and the position is still short by more than the minimum transfer amount.

While a margin call is overdue, `roll` is refused with `MarginCallOverdue`, so a position cannot roll its way out of a default.

## After a default

The close-out is recorded (`close_out`). If any collateral or cash could not be delivered to the seller at the time (a frozen account, a paused token), the seller collects it later with `claim_close_out`. It is refused with `NothingToClaim` when nothing is pending.
