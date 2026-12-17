//! # gw2-core
//!
//! The companion's domain, free of any UI: the app's views call into it, tests run it
//! headless. It talks to the GW2 API through `gw2-api` and stores through `gw2-db`.
//!
//! API types (ids, `Coin`, endpoint records) are gw2-api's and are used as they are;
//! this crate adds what the app knows and decides on top of them.
//!
//! gw2-api runs on tokio; the UI does not. [`Companion`] owns a small tokio runtime and
//! hands out plain `Send` futures, so any executor (GPUI's included) can await them.

mod companion;
pub mod dashboard;
mod error;
pub mod key;
pub mod plan;

pub use companion::{Companion, KeyChanges};
pub use error::Error;
