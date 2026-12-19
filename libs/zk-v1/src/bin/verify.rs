//! zsa-zk-verify — JSON on stdin → JSON result on stdout.

use std::io::{Read, Write};

use zsa_zk_v1::{verify_asset_balance, PublicInputs};

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("stdin");
    let value: serde_json::Value = serde_json::from_str(&input).unwrap_or(serde_json::Value::Null);
    let proof = value.get("proof").and_then(|v| v.as_str()).unwrap_or("");
    let pi = value.get("publicInputs").cloned().unwrap_or(serde_json::Value::Null);
    let get = |k: &str, alt: &str| {
        pi.get(k)
            .or_else(|| pi.get(alt))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let public = PublicInputs {
        weight_raw: get("weightRaw", "weight_raw"),
        snapshot_root: get("snapshotRoot", "snapshot_root"),
        context_hash: get("contextHash", "context_hash"),
        note_count: {
            let s = get("noteCount", "note_count");
            if s.is_empty() { "0".to_string() } else { s }
        },
        note_set_root: get("noteSetRoot", "note_set_root"),
    };
    let result = match verify_asset_balance(proof, &public) {
        Ok(()) => serde_json::json!({ "valid": true, "proofKind": "zk-v1" }),
        Err(e) => serde_json::json!({ "valid": false, "error": e.to_string(), "proofKind": "zk-v1" }),
    };
    let mut out = std::io::stdout();
    writeln!(out, "{result}").ok();
}
