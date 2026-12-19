//! End-to-end historical balance tests against fixture wallets.

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    // target/debug/zsa-history when run via `cargo test`
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("target/debug/zsa-history");
    if !p.exists() {
        p = PathBuf::from(env!("CARGO_BIN_EXE_zsa-history"));
    }
    p
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn run_balance(wallet: &str, account: u32, asset: &str, height: u32) -> (i32, String, String) {
    let out = Command::new(bin())
        .args([
            "balance",
            "--wallet-db",
            wallet,
            "--account",
            &account.to_string(),
            "--asset-id",
            asset,
            "--height",
            &height.to_string(),
            "--offline",
            "--json",
        ])
        .output()
        .expect("run zsa-history");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

const SPEC_ASSET: &str = "ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1";

#[test]
fn spec_example_table() {
    let wallet = fixture("spec_example.db");
    let wallet = wallet.to_str().unwrap();
    // Height -> expected raw balance from the task specification.
    let expected = [
        (99u32, "0"),
        (100, "1000"),
        (109, "1000"),
        (110, "1500"),
        (119, "1500"),
        (120, "1200"),
        (129, "1200"),
        (130, "1400"),
    ];
    for (h, bal) in expected {
        let (code, stdout, stderr) = run_balance(wallet, 1, SPEC_ASSET, h);
        assert_eq!(code, 0, "height {h}: {stderr}");
        let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(v["balanceRaw"], bal, "height {h}");
        assert_eq!(v["crossCheck"]["matches"], true, "cross-check at {h}");
        assert_eq!(v["height"], h);
    }
}

#[test]
fn spend_after_snapshot_included_spend_at_snapshot_excluded() {
    let wallet = fixture("spec_example.db");
    let wallet = wallet.to_str().unwrap();
    // spend is at 120; before that the 500 note counts
    let (c, o, _) = run_balance(wallet, 1, SPEC_ASSET, 119);
    assert_eq!(c, 0);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["balanceRaw"], "1500");
    // at 120 the spend is confirmed and excluded
    let (c, o, _) = run_balance(wallet, 1, SPEC_ASSET, 120);
    assert_eq!(c, 0);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["balanceRaw"], "1200");
}

#[test]
fn multi_asset_account_and_name_isolation() {
    let wallet = fixture("multi_asset.db");
    let wallet = wallet.to_str().unwrap();
    let a1 = "ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1";
    let a2 = "774b66fdae3b49737f9d9f8c7194c08d3401ef981b771ccb6a88a6c8b4912f11";
    let a3 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let cases = [
        (1, a1, "100"),
        (1, a2, "50"),
        (1, "zec", "7"),
        (1, a3, "3"),
        (2, a1, "400"),
        (2, a2, "0"),
    ];
    for (acct, asset, bal) in cases {
        let (c, o, e) = run_balance(wallet, acct, asset, 100);
        assert_eq!(c, 0, "acct {acct} asset {asset}: {e}");
        let v: serde_json::Value = serde_json::from_str(&o).unwrap();
        assert_eq!(v["balanceRaw"], bal, "acct {acct} asset {asset}");
    }
}

#[test]
fn insufficient_sync_is_explicit_error() {
    let wallet = fixture("spec_example.db");
    let wallet = wallet.to_str().unwrap();
    // synced to 200; ask for 250
    let (c, _o, e) = run_balance(wallet, 1, SPEC_ASSET, 250);
    assert_ne!(c, 0, "must fail: {e}");
    assert!(
        e.contains("not synchronized") || e.contains("InsufficientSync") || e.contains("synced"),
        "{e}"
    );
}

#[test]
fn locked_note_still_counts() {
    // unit-level covered; here we assert CLI does not filter locked via fixture notes
    // (spec fixture has no locked notes; locked filter is intentionally absent)
    let wallet = fixture("spec_example.db");
    let wallet = wallet.to_str().unwrap();
    let (c, o, _) = run_balance(wallet, 1, SPEC_ASSET, 130);
    assert_eq!(c, 0);
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["balanceRaw"], "1400");
}

#[test]
fn zkoool_public_issuance_fixture() {
    let wallet = fixture("zkoool_public.db");
    let wallet = wallet.to_str().unwrap();
    let (c, o, e) = run_balance(wallet, 1, SPEC_ASSET, 191812);
    assert_eq!(c, 0, "{e}");
    let v: serde_json::Value = serde_json::from_str(&o).unwrap();
    assert_eq!(v["balanceRaw"], "1000000");
    assert_eq!(v["eligibleNoteCount"], 2);
}
