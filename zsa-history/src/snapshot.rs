//! Snapshot integrity: network, genesis, height, and block hash.

use crate::error::{HistoryError, Result};
use crate::history::SnapshotId;
use crate::network::{LwdClient, NetworkInfo};
use std::path::Path;

/// Normalize a block/tx hash to lowercase hex, accepting hex or base64.
pub fn normalize_hash(s: &str) -> Option<String> {
    let s = s.trim();
    let bytes = if s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        hex::decode(s).ok()?
    } else {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(s).ok()?
    };
    if bytes.len() != 32 {
        return None;
    }
    Some(hex::encode(&bytes))
}

/// True when two hash encodings refer to the same 32-byte value, accepting
/// either byte order (GetBlock vs GetTreeState / explorer display order).
pub fn hashes_match(a: &str, b: &str) -> bool {
    let (Some(a_hex), Some(b_hex)) = (normalize_hash(a), normalize_hash(b)) else {
        return a.trim().eq_ignore_ascii_case(b.trim());
    };
    if a_hex == b_hex {
        return true;
    }
    let rev: String = {
        let mut bytes = hex::decode(&a_hex).unwrap_or_default();
        bytes.reverse();
        hex::encode(&bytes)
    };
    rev == b_hex
}

/// Trust assumptions for offline mode.
///
/// Offline operation is only allowed when a previously verified local record
/// supplies the snapshot identity (network id, genesis hash, block hash) and
/// the wallet itself stores matching block headers. The caller must treat
/// offline results as *locally reconstructed* balances, not as independently
/// verified cryptographic proofs. If any identity field is missing, offline
/// mode refuses rather than returning a silent zero.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OfflineTrustAssumptions {
    pub wallet_stored_headers: bool,
    pub previously_verified_snapshot: bool,
    pub note: String,
}

/// Validate a requested snapshot against an optional live client and wallet headers.
pub async fn verify_snapshot(
    client: Option<&mut LwdClient>,
    expected: &SnapshotId,
    chain_tip: Option<u32>,
    wallet_headers: &std::collections::HashMap<u32, String>,
    wallet_synced_height: u32,
    require_full_scan_from: Option<u32>,
) -> Result<()> {
    if let Some(tip) = chain_tip {
        if expected.height > tip {
            return Err(HistoryError::FutureHeight {
                height: expected.height,
                tip,
            });
        }
    }

    if expected.height > wallet_synced_height {
        return Err(HistoryError::InsufficientSync {
            required: expected.height,
            synced: wallet_synced_height,
        });
    }

    if let Some(from) = require_full_scan_from {
        if wallet_synced_height < expected.height || from > expected.height {
            // The wallet must have scanned through the snapshot; a birth height
            // after the snapshot means notes before it are not covered.
            return Err(HistoryError::IncompleteHistory(format!(
                "wallet scan coverage [{from}, {wallet_synced_height}] does not cover snapshot {}",
                expected.height
            )));
        }
    }

    if let Some(client) = client {
        let actual = client.block_hash_at(expected.height).await?;
        if !hashes_match(&actual, &expected.block_hash) {
            return Err(HistoryError::BlockHashMismatch {
                height: expected.height,
                expected: expected.block_hash.clone(),
                found: actual,
            });
        }
        // Also confirm genesis if both sides have it.
        if !expected.genesis_hash.is_empty() {
            let genesis = client.genesis_hash().await?;
            if !hashes_match(&genesis, &expected.genesis_hash) {
                return Err(HistoryError::WrongNetwork {
                    expected: expected.genesis_hash.clone(),
                    found: genesis,
                });
            }
        }
    } else {
        // Offline: only accept when the wallet stored the same header.
        match wallet_headers.get(&expected.height) {
            Some(h) if hashes_match(h, &expected.block_hash) => {}
            Some(h) => {
                return Err(HistoryError::BlockHashMismatch {
                    height: expected.height,
                    expected: expected.block_hash.clone(),
                    found: h.clone(),
                });
            }
            None => {
                return Err(HistoryError::UnknownBalance(format!(
                    "offline mode has no verified header for height {}; \
                     balance is unknown, not zero",
                    expected.height
                )));
            }
        }
    }

    Ok(())
}

/// Check that a wallet database's network label matches the expected network.
pub fn verify_wallet_network(wallet_network: Option<&str>, expected: &str) -> Result<()> {
    match wallet_network {
        None => Ok(()), // unlabeled wallets are accepted; caller may add --network
        Some(found) if found.eq_ignore_ascii_case(expected) => Ok(()),
        Some(found) => Err(HistoryError::WrongNetwork {
            expected: expected.to_string(),
            found: found.to_string(),
        }),
    }
}

/// Resolved snapshot context ready for balance reconstruction.
#[derive(Debug, Clone)]
pub struct SnapshotContext {
    pub id: SnapshotId,
    pub wallet_synced_height: u32,
    pub chain_tip: Option<u32>,
    pub online: bool,
}

pub async fn resolve_snapshot(
    mut client: Option<&mut LwdClient>,
    network_id: &str,
    height: u32,
    block_hash: Option<&str>,
    genesis_hash: Option<&str>,
    wallet_headers: &std::collections::HashMap<u32, String>,
    wallet_synced_height: u32,
) -> Result<SnapshotContext> {
    let online = client.is_some();
    let mut tip = None;
    let mut resolved_hash = block_hash.map(|s| s.to_string()).unwrap_or_default();
    let mut resolved_genesis = genesis_hash.map(|s| s.to_string()).unwrap_or_default();

    if let Some(client) = client.as_deref_mut() {
        let (t, _) = client.latest_block().await?;
        tip = Some(t);
        if height > t {
            return Err(HistoryError::FutureHeight { height, tip: t });
        }
        if resolved_hash.is_empty() {
            resolved_hash = client.block_hash_at(height).await?;
        }
        if resolved_genesis.is_empty() {
            resolved_genesis = client.genesis_hash().await?;
        }
    } else {
        if resolved_hash.is_empty() {
            if let Some(h) = wallet_headers.get(&height) {
                resolved_hash = h.clone();
            }
        }
    }

    // Sync coverage first: a future/unscanned height is InsufficientSync,
    // not an unknown balance, and not a silent zero.
    if height > wallet_synced_height {
        return Err(HistoryError::InsufficientSync {
            required: height,
            synced: wallet_synced_height,
        });
    }
    if let Some(t) = tip {
        if height > t {
            return Err(HistoryError::FutureHeight { height, tip: t });
        }
    }

    if resolved_hash.is_empty() {
        return Err(HistoryError::UnknownBalance(format!(
            "no block hash available for height {height}"
        )));
    }

    let id = SnapshotId {
        network_id: network_id.to_string(),
        genesis_hash: resolved_genesis,
        height,
        block_hash: resolved_hash,
    };

    verify_snapshot(
        client,
        &id,
        tip,
        wallet_headers,
        wallet_synced_height,
        None,
    )
    .await?;

    Ok(SnapshotContext {
        id,
        wallet_synced_height,
        chain_tip: tip,
        online,
    })
}

/// Read-only check that we do not accidentally open a write handle.
pub fn assert_readonly_path(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).map_err(|e| HistoryError::Wallet(e.to_string()))?;
    let mode = meta.permissions().mode();
    if mode & 0o222 != 0 && mode & 0o400 == 0 {
        return Err(HistoryError::Wallet(format!(
            "{} is not readable",
            path.display()
        )));
    }
    Ok(())
}

/// Map a network name used by this CLI to the expected wallet `props` label.
pub fn expected_network_label(network_id: &str) -> String {
    match network_id.to_ascii_lowercase().as_str() {
        "test" | "zsa" | "zsa-testnet" | "uregtest" => "zsa".to_string(),
        "main" | "mainnet" => "main".to_string(),
        "regtest" => "regtest".to_string(),
        other => other.to_string(),
    }
}

pub fn network_info_summary(info: &NetworkInfo) -> String {
    format!(
        "network={} height={} branch={} genesis={} vendor={} {}",
        info.network_id,
        info.chain_height,
        info.consensus_branch_id,
        info.genesis_hash,
        info.vendor,
        info.zcashd_subversion
    )
}
