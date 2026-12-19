//! Error types for zsa-history.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("invalid note amount: {0}")]
    InvalidNoteAmount(String),

    #[error("integer overflow while accumulating balance")]
    Overflow,

    #[error("wallet database error: {0}")]
    Wallet(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("snapshot error: {0}")]
    Snapshot(String),

    #[error("unsupported asset identifier: {0}")]
    UnsupportedAsset(String),

    #[error("wallet belongs to a different network (expected {expected}, found {found})")]
    WrongNetwork { expected: String, found: String },

    #[error("wallet is not synchronized to height {required} (synced to {synced})")]
    InsufficientSync { required: u32, synced: u32 },

    #[error("incomplete historical scan coverage: {0}")]
    IncompleteHistory(String),

    #[error("block hash mismatch at height {height}: expected {expected}, found {found}")]
    BlockHashMismatch {
        height: u32,
        expected: String,
        found: String,
    },

    #[error("snapshot height {height} is above the chain tip {tip}")]
    FutureHeight { height: u32, tip: u32 },

    #[error("unknown or orphaned snapshot block at height {height}")]
    UnknownBlock { height: u32 },

    #[error("account {0} not found")]
    UnknownAccount(u32),

    #[error("no historical data for the requested snapshot; balance is unknown (not zero)")]
    UnknownBalance(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, HistoryError>;
