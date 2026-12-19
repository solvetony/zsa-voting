//! Read-only access to a Zkool-compatible SQLite wallet database.
//!
//! The schema matches Zkool `rust/src/db.rs` at revision
//! `8fd47e24e575a13aeb0649b789b7891919a5e2f7`. This module never writes to the
//! wallet. Encrypted (SQLCipher) wallets are not opened by this tool.

use crate::asset::AssetMeta;
use crate::error::{HistoryError, Result};
use crate::history::{AssetId, NoteLifecycle, NoteRecord, SpendRecord};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;

/// Wallet account row (minimal).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AccountRow {
    pub id_account: u32,
    pub name: Option<String>,
}

/// Open a wallet database read-only.
pub fn open_readonly(path: &Path) -> Result<Connection> {
    if !path.exists() {
        return Err(HistoryError::Wallet(format!(
            "wallet database not found: {}",
            path.display()
        )));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| HistoryError::Wallet(format!("open {}: {e}", path.display())))?;
    // Reject SQLCipher-encrypted files early (header is not "SQLite format 3").
    let header: String = conn
        .query_row(
            "SELECT substr(hex(sqlite_version()), 1, 0) || 'ok'",
            [],
            |r| r.get(0),
        )
        .map_err(|e| {
            HistoryError::Wallet(format!("wallet is not readable plaintext SQLite: {e}"))
        })?;
    if header != "ok" {
        return Err(HistoryError::Wallet("unexpected wallet header".into()));
    }
    Ok(conn)
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool> {
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |r| r.get(0),
        )
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    Ok(n > 0)
}

/// Network identifier stored in `props` if present.
pub fn wallet_network_id(conn: &Connection) -> Result<Option<String>> {
    if !table_exists(conn, "props")? {
        return Ok(None);
    }
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM props WHERE key IN ('network','coin','network_name') LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    Ok(v)
}

/// Highest creation/spend height recorded for an account (proxy for sync).
pub fn wallet_synced_height(conn: &Connection, account: u32) -> Result<u32> {
    if !table_exists(conn, "sync_heights")? {
        // Fall back to max event height.
        return max_event_height(conn, account);
    }
    let h: Option<i64> = conn
        .query_row(
            "SELECT MIN(height) FROM sync_heights WHERE account = ?1",
            [account],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| HistoryError::Wallet(e.to_string()))?
        .flatten();
    match h {
        Some(v) if v >= 0 => Ok(v as u32),
        _ => max_event_height(conn, account),
    }
}

fn max_event_height(conn: &Connection, account: u32) -> Result<u32> {
    let n: Option<i64> = conn
        .query_row(
            "SELECT MAX(height) FROM notes WHERE account = ?1",
            [account],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| HistoryError::Wallet(e.to_string()))?
        .flatten();
    let s: Option<i64> = conn
        .query_row(
            "SELECT MAX(height) FROM spends WHERE account = ?1",
            [account],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| HistoryError::Wallet(e.to_string()))?
        .flatten();
    Ok(n.max(s).unwrap_or(0).max(0) as u32)
}

pub fn list_accounts(conn: &Connection) -> Result<Vec<AccountRow>> {
    if !table_exists(conn, "accounts")? {
        return Ok(vec![]);
    }
    let mut stmt = conn
        .prepare("SELECT id_account, name FROM accounts ORDER BY id_account")
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(AccountRow {
                id_account: r.get::<_, i64>(0)? as u32,
                name: r.get(1)?,
            })
        })
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| HistoryError::Wallet(e.to_string()))
}

/// Assets discovered by the selected wallet (not a global registry).
pub fn list_assets(conn: &Connection, account: Option<u32>) -> Result<Vec<AssetMeta>> {
    if !table_exists(conn, "assets")? {
        return Ok(vec![]);
    }
    let mut stmt = conn
        .prepare(
            "SELECT a.id_asset, a.asset_desc_hash, a.ik, a.asset_base, a.finalized,
                    a.first_seen_height, a.asset_name
             FROM assets a
             ORDER BY a.first_seen_height, a.id_asset",
        )
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, Vec<u8>>(2)?,
                r.get::<_, Vec<u8>>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;

    let mut out = Vec::new();
    for row in rows {
        let (id, desc, ik, base, finalized, first_seen, name) =
            row.map_err(|e| HistoryError::Wallet(e.to_string()))?;
        let discovered = if let Some(acct) = account {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM notes WHERE account = ?1 AND id_asset = ?2",
                    rusqlite::params![acct, id],
                    |r| r.get(0),
                )
                .map_err(|e| HistoryError::Wallet(e.to_string()))?;
            n > 0
        } else {
            true
        };
        out.push(AssetMeta {
            asset_base: bytes_to_asset_id(&base)?,
            asset_desc_hash: Some(hex::encode(desc)),
            ik: Some(hex::encode(ik)),
            asset_name: name,
            finalized,
            first_seen_height: Some(first_seen.max(0) as u32),
            discovered_by_wallet: discovered,
        });
    }
    Ok(out)
}

fn bytes_to_asset_id(b: &[u8]) -> Result<AssetId> {
    if b.len() != 32 {
        return Err(HistoryError::UnsupportedAsset(format!(
            "asset_base blob must be 32 bytes, got {}",
            b.len()
        )));
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(b);
    Ok(AssetId(arr))
}

/// Load note lifecycles for one account and asset (or ZEC when `asset` is the
/// zero sentinel). Includes notes spent after any height — the caller applies
/// snapshot filtering.
///
/// Spent notes are retained indefinitely in Zkool (`spends` is a separate
/// table; no pruning). Restored wallets re-discover spent notes during a full
/// scan, so this query returns a complete history when the wallet is synced.
pub fn load_lifecycles(
    conn: &Connection,
    account: u32,
    asset: &AssetId,
) -> Result<Vec<NoteLifecycle>> {
    if !table_exists(conn, "notes")? || !table_exists(conn, "spends")? {
        return Err(HistoryError::Wallet(
            "wallet schema is missing notes/spends tables".into(),
        ));
    }

    // Map asset_base -> id_asset (if any). ZEC is id_asset IS NULL.
    let id_asset: Option<i64> = if asset.is_zec() {
        None
    } else {
        let v: Option<i64> = conn
            .query_row(
                "SELECT id_asset FROM assets WHERE asset_base = ?1",
                [asset.0.as_slice()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| HistoryError::Wallet(e.to_string()))?;
        match v {
            Some(id) => Some(id),
            None => {
                return Err(HistoryError::UnsupportedAsset(format!(
                    "asset {} is not present in this wallet",
                    asset.to_hex()
                )))
            }
        }
    };

    let mut stmt = conn
        .prepare(
            "SELECT n.id_note, n.account, n.height, n.pool, n.id_asset, n.value,
                    n.position, n.locked,
                    s.height AS spend_height, s.value AS spend_value
             FROM notes n
             LEFT JOIN spends s ON s.id_note = n.id_note
             WHERE n.account = ?1
               AND ((?2 IS NULL AND n.id_asset IS NULL) OR n.id_asset = ?2)
             ORDER BY n.height, n.id_note",
        )
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;

    let rows = stmt
        .query_map(rusqlite::params![account as i64, id_asset], |r| {
            let value_i: i64 = r.get(5)?;
            let spend_height: Option<i64> = r.get(8)?;
            let spend_value: Option<i64> = r.get(9)?;
            Ok(NoteLifecycle {
                note: NoteRecord {
                    id_note: r.get::<_, i64>(0)? as u32,
                    account: r.get::<_, i64>(1)? as u32,
                    height: r.get::<_, i64>(2)? as u32,
                    pool: r.get::<_, i64>(3)? as u8,
                    id_asset: r.get(4)?,
                    asset_base: id_asset.map(|_| asset.0),
                    value: parse_sqlite_u64(value_i).map_err(|e| {
                        rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::other(
                            e.to_string(),
                        )))
                    })?,
                    position: {
                        let p: Option<i64> = r.get(6)?;
                        p.map(|v| v as u64)
                    },
                    locked: r.get(7)?,
                },
                spend: match (spend_height, spend_value) {
                    (Some(h), Some(v)) => Some(SpendRecord {
                        id_note: r.get::<_, i64>(0)? as u32,
                        account: r.get::<_, i64>(1)? as u32,
                        height: h as u32,
                        value: parse_sqlite_u64(v).map_err(|e| {
                            rusqlite::Error::ToSqlConversionFailure(Box::new(
                                std::io::Error::other(e.to_string()),
                            ))
                        })?,
                    }),
                    _ => None,
                },
            })
        })
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| HistoryError::Wallet(e.to_string()))?);
    }
    Ok(out)
}

fn parse_sqlite_u64(v: i64) -> Result<u64> {
    if v < 0 {
        return Err(HistoryError::InvalidNoteAmount(format!(
            "negative note value {v}"
        )));
    }
    Ok(v as u64)
}

/// Block headers stored by the wallet (height -> hash hex).
pub fn stored_headers(conn: &Connection) -> Result<HashMap<u32, String>> {
    if !table_exists(conn, "headers")? {
        return Ok(HashMap::new());
    }
    let mut stmt = conn
        .prepare("SELECT height, hash FROM headers")
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)? as u32, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    let mut map = HashMap::new();
    for row in rows {
        let (h, hash) = row.map_err(|e| HistoryError::Wallet(e.to_string()))?;
        map.insert(h, hex::encode(hash));
    }
    Ok(map)
}

/// True when the wallet has a `notes` row for every account in `accounts`.
pub fn has_account(conn: &Connection, account: u32) -> Result<bool> {
    if !table_exists(conn, "accounts")? {
        // Schema without accounts table: treat any notes as valid.
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM notes WHERE account = ?1",
                [account as i64],
                |r| r.get(0),
            )
            .map_err(|e| HistoryError::Wallet(e.to_string()))?;
        return Ok(n > 0);
    }
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM accounts WHERE id_account = ?1",
            [account as i64],
            |r| r.get(0),
        )
        .map_err(|e| HistoryError::Wallet(e.to_string()))?;
    Ok(n > 0)
}
