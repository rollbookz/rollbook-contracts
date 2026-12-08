# Events

Both contracts publish events with `#[contractevent]`. The first topic is the event name in snake_case; fields marked as topics follow it, and the remaining fields are the event's data map. The Rollbook backend indexes the repo contract's events to build positions, notices and webhooks (`chain.<name>` webhook types), and the desk shows them as a repo's timeline. This page is built from `events.rs` in each contract.

Amounts are `i128` in the token's smallest unit, prices have 18 decimals, and times are Unix seconds.

## Repo agreement

### Administration

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `config_updated` | — | `admin: Address`, `price_adapter: Address`, `keeper: Address`, `paused: bool` |
| `counterparty_updated` | `account: Address` | `approved: bool` |
| `cash_asset_updated` | `token: Address` | `currency: Symbol`, `enabled: bool` |
| `collateral_asset_updated` | `token: Address` | `min_haircut_bps: u32`, `enabled: bool` |

### Master agreements

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `agreement_proposed` | `id: u64` | `party_a: Address`, `party_b: Address`, `kind: AgreementKind`, `document_hash: BytesN<32>` |
| `agreement_signed` | `id: u64` | `signed_by: Address` |
| `agreement_terminated` | `id: u64` | `by: Address` |

### Repo lifecycle

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `repo_proposed` | `id: u64` | `agreement_id: u64`, `proposer: Address`, `seller: Address`, `buyer: Address`, `kind: RepoKind`, `purchase_price: i128`, `collateral_units: i128` |
| `repo_cancelled` | `id: u64` | — |
| `repo_opened` | `id: u64` | `purchase_price: i128`, `collateral_units: i128`, `maturity: u64` |
| `repo_repurchased` | `id: u64` | `repurchase_price: i128`, `cash_margin_applied: i128`, `collateral_units: i128` |
| `repo_rolled` | `id: u64` | `roll_count: u32`, `capitalised: i128`, `principal: i128`, `maturity: u64` |
| `rolling_stopped` | `id: u64` | `by: Address` |
| `termination_demanded` | `id: u64` | `by: Address`, `termination_date: u64` |

### Margin

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `margin_call_issued` | `id: u64` | `amount: i128`, `deadline: u64`, `issued_by: Address` |
| `margin_posted` | `id: u64` | `units: i128`, `cash: i128` |
| `margin_call_met` | `id: u64` | — |
| `excess_withdrawn` | `id: u64` | `units: i128`, `cash: i128` |

### Substitution

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `substitution_requested` | `id: u64` | `new_asset: Address`, `new_units: i128` |
| `substitution_approved` | `id: u64` | `old_asset: Address`, `old_units: i128`, `new_asset: Address`, `new_units: i128` |
| `substitution_cancelled` | `id: u64` | `by: Address` |

### Default

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `default_closed_out` | `id: u64` | `reason: DefaultReason`, `repurchase_price: i128`, `price: i128`, `cash_applied: i128`, `units_to_buyer: i128`, `units_to_seller: i128`, `shortfall: i128` |
| `close_out_claimed` | `id: u64` | `units: i128`, `cash: i128` |

## Price adapter

| Event | Indexed (topics) | Data |
| --- | --- | --- |
| `admin_changed` | — | `old_admin: Address`, `new_admin: Address` |
| `proxy_changed` | — | `proxy: Address` |
| `asset_configured` | `asset: Address` | `mode: PriceMode`, `quote: Symbol` |
| `asset_removed` | `asset: Address` | — |
| `asset_frozen` | `asset: Address` | `frozen: bool` |
| `nav_published` | `asset: Address` | `value: i128`, `as_of: u64`, `by_admin: bool` |

## Compatibility

Adding a field to an event, or a new event, is a minor change. Renaming or removing either breaks indexers: it needs a version bump and a linked issue in rollbook-backend. The backend reads each contract's `version()` at startup and warns when it does not support it.
