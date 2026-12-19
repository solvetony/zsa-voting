//! Reorganization / orphaned snapshot rejection.
//!
//! The public testnet does not provide deterministic reorgs. These tests
//! verify the CLI rejects snapshot hashes that no longer match the canonical
//! chain (including a hash stored in the wallet that is not the chain hash).

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/zsa-history")
}

#[test]
fn mismatched_block_hash_rejected() {
    let wallet = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/zkoool_public.db");
    // Offline: wallet stores a zero hash at 191812. A different expected hash
    // is treated as a reorg/orphan and must be rejected (nonzero exit).
    let out = Command::new(bin())
        .args([
            "balance",
            "--wallet-db",
            wallet.to_str().unwrap(),
            "--account",
            "1",
            "--asset-id",
            "ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1",
            "--height",
            "191812",
            "--block-hash",
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            "--offline",
        ])
        .output()
        .unwrap();
    assert_ne!(out.status.code(), Some(0), "orphaned snapshot must fail");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("mismatch") || err.contains("unknown"), "{err}");
}
