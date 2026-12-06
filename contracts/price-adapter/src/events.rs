//! Events published by the price adapter. The first topic of each event is
//! its name in snake_case (for example `nav_published`), which is what
//! off-chain indexers filter on.

use soroban_sdk::{contractevent, Address, Symbol};

use crate::types::PriceMode;

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminChanged {
    pub old_admin: Address,
    pub new_admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProxyChanged {
    pub proxy: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetConfigured {
    #[topic]
    pub asset: Address,
    pub mode: PriceMode,
    pub quote: Symbol,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetRemoved {
    #[topic]
    pub asset: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetFrozen {
    #[topic]
    pub asset: Address,
    pub frozen: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NavPublished {
    #[topic]
    pub asset: Address,
    pub value: i128,
    pub as_of: u64,
    /// True when the admin wrote it with `override_nav`.
    pub by_admin: bool,
}
