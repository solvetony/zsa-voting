//! Live ZSA testnet checks. Ignored by default so `cargo test` stays offline.
//!
//! Run with: `cargo test --test testnet -- --ignored --nocapture`

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/zsa-history")
}

#[test]
#[ignore = "requires live https://zsa.methyl.cc"]
fn network_info_matches_known_testnet() {
    let out = Command::new(bin())
        .args([
            "network-info",
            "--lwd-url",
            "https://zsa.methyl.cc",
            "--json",
        ])
        .output()
        .expect("run network-info");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(v["networkId"], "test");
    assert_eq!(v["consensusBranchId"], "77190ad8");
    assert_eq!(
        v["genesisHash"],
        "b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303"
    );
    let height = v["chainHeight"].as_u64().unwrap();
    assert!(
        height > 191812,
        "chain should be past ZKOOL issuance, got {height}"
    );
}

#[test]
#[ignore = "requires live https://zsa.methyl.cc"]
fn zkoool_issuance_block_hash_verified() {
    let wallet = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/zkoool_public.db");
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
            "291ba0d43a2e6a1098da1ce0b58a4d27ee0220b83a0fd6602ee339287619dd02",
            "--lwd-url",
            "https://zsa.methyl.cc",
            "--json",
        ])
        .output()
        .expect("run balance online");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(v["balanceRaw"], "1000000");
    assert_eq!(v["snapshotVerified"], true);
    assert_eq!(v["crossCheck"]["matches"], true);
}
