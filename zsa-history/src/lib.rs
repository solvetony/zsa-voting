//! zsa-history: historical Zcash Shielded Asset balance reconstruction.
//!
//! The core calculation in [`history`] is pure and free of CLI/network/SQLite
//! dependencies so it can later be reused from WASM. Storage and network
//! layers are adapters around that core.

pub mod asset;
pub mod cli;
pub mod error;
pub mod history;
pub mod issuer;
pub mod network;
pub mod snapshot;
pub mod spend;
pub mod wallet;

pub use error::{HistoryError, Result};
pub use history::{
    historical_balance_series, historical_event_accounting, historical_note_selection,
    reconstruct_historical_balance, AssetId, EventAccountingBalance, HistoricalBalance,
    HistoryPoint, NoteLifecycle, NoteRecord, NoteSelectionBalance, SnapshotId, SpendRecord,
};
pub use snapshot::{hashes_match, normalize_hash, resolve_snapshot, verify_snapshot};
