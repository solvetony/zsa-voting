//! zk-v1: Halo2 proof of historical ZSA voting weight.
//!
//! Public inputs (bound to the vote):
//!   [0] weight_raw      — sum of eligible note values (u64, fits in base field)
//!   [1] snapshot_root   — Orchard/Poseidon commitment tree root at snapshot H
//!   [2] context_hash    — Poseidon(assetBase, proposalId, choice, snapshotHeight)
//!
//! Private witnesses:
//!   values[N], merkle paths[N] to `snapshot_root`, positions[N], openings[N]
//!
//! Constraints:
//!   1. sum(values) == weight_raw
//!   2. each note commitment lies on the Merkle path to snapshot_root
//!   3. each note commitment binds the same asset_base (via opening)
//!   4. context_hash matches the public vote context
//!
//! Claim-v1 (signed snapshot claim) remains the fallback proof kind.

pub mod circuit;
pub mod poseidon;
pub mod prove;
pub mod verify;

pub use prove::{prove_asset_balance, BalanceWitness, ProveOutput};
pub use verify::{verify_asset_balance, PublicInputs, VerifyError};

/// Proof kind tag embedded in JSON payloads.
pub const PROOF_KIND: &str = "zk-v1";

/// Number of eligible notes supported per proof (circuit rows).
pub const MAX_NOTES: usize = 4;

/// Poseidon Merkle depth used for note membership.
pub const MERKLE_DEPTH: usize = 16;

pub use poseidon::{context_hash, merkle_root};
