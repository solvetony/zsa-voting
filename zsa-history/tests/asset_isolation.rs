//! Asset and account isolation checks (CLI-level).

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug/zsa-history")
}

#[test]
fn assets_command_lists_wallet_discovered_assets() {
    let wallet = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/multi_asset.db");
    let out = Command::new(bin())
        .args([
            "assets",
            "--wallet-db",
            wallet.to_str().unwrap(),
            "--account",
            "1",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    assert_eq!(
        v["source"],
        "wallet-local discovery (not a global asset registry)"
    );
    let assets = v["assets"].as_array().unwrap();
    assert!(
        assets.len() >= 3,
        "expected multiple assets, got {assets:?}"
    );
    // identical names distinguished by canonical asset id
    let names: Vec<&str> = assets
        .iter()
        .filter_map(|a| a["assetName"].as_str())
        .collect();
    assert!(names.iter().filter(|n| **n == "A").count() >= 2);
}
