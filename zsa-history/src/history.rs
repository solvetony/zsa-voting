//! Pure historical ZSA balance calculation.
//!
//! This module is intentionally free of CLI, network, and SQLite dependencies
//! so it can later be compiled to WASM for browser wallet integration.

use crate::error::{HistoryError, Result};
use serde::{Deserialize, Serialize};

/// Maximum raw note value accepted by the Zcash protocol (2^63 - 1 zatoshi
/// for ZEC; ZSA note values use the same 63-bit unsigned range before
/// accumulation). We accept up to `u64::MAX` from the wire but reject values
/// that cannot be represented as a non-negative SQLite i64.
pub const MAX_NOTE_VALUE: u64 = i64::MAX as u64;

/// End-of-block snapshot identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotId {
    pub network_id: String,
    pub genesis_hash: String,
    pub height: u32,
    pub block_hash: String,
}

/// A wallet note as stored by a compatible scanner (zkool schema).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteRecord {
    pub id_note: u32,
    pub account: u32,
    /// Creation height.
    pub height: u32,
    /// Pool id (0=t, 1=sapling, 2=orchard, 3=ironwood). Advisory for ZSA.
    pub pool: u8,
    pub id_asset: Option<i64>,
    /// Canonical 32-byte asset_base. `None` means ZEC (zkool stores ZEC as id_asset NULL).
    pub asset_base: Option<[u8; 32]>,
    /// Raw integer amount. Must be non-negative and fit in 63 bits.
    pub value: u64,
    pub position: Option<u64>,
    /// Optional local lock flag. Historical ownership ignores this.
    pub locked: bool,
}

/// A confirmed spend of a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendRecord {
    pub id_note: u32,
    pub account: u32,
    /// Confirmed spend height.
    pub height: u32,
    /// Raw value of the spent note (non-negative).
    pub value: u64,
}

/// A note with its spend, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteLifecycle {
    pub note: NoteRecord,
    pub spend: Option<SpendRecord>,
}

/// Historical balance result for Method A (note selection).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSelectionBalance {
    pub balance_raw: u128,
    pub eligible_note_count: u32,
    pub height: u32,
    pub method: String,
}

/// Historical balance result for Method B (event accounting).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventAccountingBalance {
    pub balance_raw: u128,
    pub received_raw: u128,
    pub spent_raw: u128,
    pub height: u32,
    pub method: String,
}

/// Combined reconstruction with cross-check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoricalBalance {
    pub note_selection: NoteSelectionBalance,
    pub event_accounting: EventAccountingBalance,
    pub matches: bool,
}

/// Canonical asset identifier: 32-byte asset_base (Pallas point) in
/// big-endian wire form. ZEC is represented by the 32-zero sentinel, matching
/// zkool's storage convention.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetId(pub [u8; 32]);

impl Serialize for AssetId {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for AssetId {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        AssetId::from_hex(&s).map_err(serde::de::Error::custom)
    }
}

impl AssetId {
    pub fn zec() -> Self {
        AssetId([0u8; 32])
    }

    pub fn is_zec(&self) -> bool {
        self.0 == [0u8; 32]
    }

    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn from_hex(s: &str) -> Result<Self> {
        let bytes = hex::decode(s.trim_start_matches("0x"))
            .map_err(|e| HistoryError::UnsupportedAsset(format!("invalid hex asset id: {e}")))?;
        let len = bytes.len();
        let arr: [u8; 32] = bytes.try_into().map_err(|_: Vec<u8>| {
            HistoryError::UnsupportedAsset(format!("asset id must be 32 bytes, got {len}"))
        })?;
        Ok(AssetId(arr))
    }
}

impl std::fmt::Display for AssetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}

fn parse_value(raw: u64) -> Result<u128> {
    if raw > MAX_NOTE_VALUE {
        return Err(HistoryError::InvalidNoteAmount(format!(
            "note value {raw} exceeds protocol maximum {MAX_NOTE_VALUE}"
        )));
    }
    Ok(raw as u128)
}

fn add_u128(acc: u128, v: u128) -> Result<u128> {
    acc.checked_add(v).ok_or(HistoryError::Overflow)
}

/// Is this note eligible at end-of-block `height` for `account` / `asset`?
///
/// Eligibility (end-of-block snapshot semantics):
/// - belongs to the account
/// - asset matches (ZEC sentinel or exact asset_base)
/// - creation height <= snapshot height
/// - not spent, or confirmed spend height > snapshot height
///
/// Locally locked notes remain historically eligible. Pending transactions
/// are invisible here; only confirmed creation/spend heights matter.
pub fn is_eligible(lifecycle: &NoteLifecycle, account: u32, asset: &AssetId, height: u32) -> bool {
    let note = &lifecycle.note;
    if note.account != account {
        return false;
    }
    if note.height > height {
        return false;
    }
    // Spent in this block or earlier => not eligible at end-of-block height.
    if let Some(sp) = &lifecycle.spend {
        if sp.height <= height {
            return false;
        }
    }
    note_matches_asset(&note.asset_base, asset)
}

/// Match a note's asset_base against the requested asset.
/// ZEC is the 32-zero sentinel (and `None` / `id_asset IS NULL` in zkool).
pub fn note_matches_asset(note_asset: &Option<[u8; 32]>, asset: &AssetId) -> bool {
    match (note_asset, asset.is_zec()) {
        (None, true) => true,
        (Some(base), true) => *base == [0u8; 32],
        (None, false) => false,
        (Some(base), false) => *base == asset.0,
    }
}

/// Method A — Historical note selection.
///
/// Sums the raw value of every eligible note. Notes spent after the snapshot
/// remain included. Notes created after the snapshot are excluded. Notes
/// spent in the snapshot block itself are excluded (spend height <= H).
pub fn historical_note_selection(
    lifecycles: &[NoteLifecycle],
    account: u32,
    asset: &AssetId,
    height: u32,
) -> Result<NoteSelectionBalance> {
    let mut acc: u128 = 0;
    let mut count: u32 = 0;
    for lc in lifecycles {
        if !is_eligible(lc, account, asset, height) {
            continue;
        }
        acc = add_u128(acc, parse_value(lc.note.value)?)?;
        count = count.checked_add(1).ok_or(HistoryError::Overflow)?;
    }
    Ok(NoteSelectionBalance {
        balance_raw: acc,
        eligible_note_count: count,
        height,
        method: "historical-note-selection".to_string(),
    })
}

/// Method B — Historical event accounting.
///
/// `balance = (sum of note values created at height <= H)
///           - (sum of spent note values whose spend height <= H)`
///
/// Change notes are ordinary received notes and are naturally included.
/// Self-transfers produce a spend plus a new receive; both sides are
/// accounted at the correct heights. Burns reduce balance only through
/// spends of owned notes (no double-count of outgoing payment amounts).
pub fn historical_event_accounting(
    lifecycles: &[NoteLifecycle],
    account: u32,
    asset: &AssetId,
    height: u32,
) -> Result<EventAccountingBalance> {
    let mut received: u128 = 0;
    let mut spent: u128 = 0;
    for lc in lifecycles {
        let note = &lc.note;
        if note.account != account {
            continue;
        }
        if !note_matches_asset(&note.asset_base, asset) {
            continue;
        }
        if note.height <= height {
            received = add_u128(received, parse_value(note.value)?)?;
        }
        if let Some(sp) = &lc.spend {
            if sp.account != account {
                return Err(HistoryError::Other(format!(
                    "spend account {} does not match note account {} for note {}",
                    sp.account, note.account, note.id_note
                )));
            }
            if sp.height <= height {
                // Prefer the spend's recorded value (must match the note).
                let v = if sp.value != note.value {
                    return Err(HistoryError::InvalidNoteAmount(format!(
                        "spend value {} does not match note {} value {}",
                        sp.value, note.id_note, note.value
                    )));
                } else {
                    sp.value
                };
                spent = add_u128(spent, parse_value(v)?)?;
            }
        }
    }
    let balance = received.checked_sub(spent).ok_or(HistoryError::Overflow)?;
    Ok(EventAccountingBalance {
        balance_raw: balance,
        received_raw: received,
        spent_raw: spent,
        height,
        method: "historical-event-accounting".to_string(),
    })
}

/// Run both methods and require agreement.
pub fn reconstruct_historical_balance(
    lifecycles: &[NoteLifecycle],
    account: u32,
    asset: &AssetId,
    height: u32,
) -> Result<HistoricalBalance> {
    let note_selection = historical_note_selection(lifecycles, account, asset, height)?;
    let event_accounting = historical_event_accounting(lifecycles, account, asset, height)?;
    let matches = note_selection.balance_raw == event_accounting.balance_raw;
    Ok(HistoricalBalance {
        note_selection,
        event_accounting,
        matches,
    })
}

/// One height step in a balance history series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub height: u32,
    pub balance_raw: u128,
    pub eligible_note_count: u32,
    /// Notes created at this height (net of the snapshot rule).
    pub created_raw: u128,
    /// Note value spent at this height.
    pub spent_raw: u128,
}

/// Historical balance series over `[from_height, to_height]` at event heights
/// (and the range endpoints). Avoids per-block work: only creation/spend
/// heights and the endpoints are evaluated.
pub fn historical_balance_series(
    lifecycles: &[NoteLifecycle],
    account: u32,
    asset: &AssetId,
    from_height: u32,
    to_height: u32,
) -> Result<Vec<HistoryPoint>> {
    if from_height > to_height {
        return Err(HistoryError::Other(format!(
            "from-height {from_height} is greater than to-height {to_height}"
        )));
    }
    let mut heights: Vec<u32> = vec![from_height, to_height];
    for lc in lifecycles {
        if lc.note.account != account {
            continue;
        }
        if !note_matches_asset(&lc.note.asset_base, asset) {
            continue;
        }
        if lc.note.height >= from_height && lc.note.height <= to_height {
            heights.push(lc.note.height);
        }
        if let Some(sp) = &lc.spend {
            if sp.height >= from_height && sp.height <= to_height {
                heights.push(sp.height);
            }
        }
    }
    heights.sort_unstable();
    heights.dedup();

    let mut series = Vec::with_capacity(heights.len());
    for h in heights {
        let bal = historical_note_selection(lifecycles, account, asset, h)?;
        let mut created_raw = 0u128;
        let mut spent_raw = 0u128;
        for lc in lifecycles {
            if !is_eligible(lc, account, asset, h) && lc.note.height != h {
                // still count spends at h below
            }
            if lc.note.account == account {
                let asset_ok = note_matches_asset(&lc.note.asset_base, asset);
                if asset_ok && lc.note.height == h {
                    created_raw = add_u128(created_raw, parse_value(lc.note.value)?)?;
                }
                if asset_ok {
                    if let Some(sp) = &lc.spend {
                        if sp.height == h {
                            spent_raw = add_u128(spent_raw, parse_value(sp.value)?)?;
                        }
                    }
                }
            }
        }
        series.push(HistoryPoint {
            height: h,
            balance_raw: bal.balance_raw,
            eligible_note_count: bal.eligible_note_count,
            created_raw,
            spent_raw,
        });
    }
    Ok(series)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32, account: u32, height: u32, value: u64, id_asset: Option<i64>) -> NoteRecord {
        let asset_base = id_asset.map(|i| [i as u8; 32]);
        NoteRecord {
            id_note: id,
            account,
            height,
            pool: 2,
            id_asset,
            asset_base,
            value,
            position: None,
            locked: false,
        }
    }

    fn lc(n: NoteRecord, spend: Option<SpendRecord>) -> NoteLifecycle {
        NoteLifecycle { note: n, spend }
    }

    /// Illustrative fixture from the task specification:
    /// receive 1000@100, 500@110, spend 300@120, receive 200@130.
    fn spec_fixture() -> Vec<NoteLifecycle> {
        vec![
            lc(note(1, 1, 100, 1000, Some(1)), None),
            lc(note(2, 1, 110, 500, Some(1)), None),
            // Partial spend: a 1000-note is not how wallets do change, so we
            // model a spend of a dedicated 300-value note created at 115.
            lc(note(3, 1, 115, 300, Some(1)), None),
            lc(note(4, 1, 130, 200, Some(1)), None),
            // Spend of note 3 at 120.
            lc(
                note(3, 1, 115, 300, Some(1)),
                Some(SpendRecord {
                    id_note: 3,
                    account: 1,
                    height: 120,
                    value: 300,
                }),
            ),
        ]
    }

    #[test]
    fn spec_example_heights() {
        // The table in the task: the spend of 300 happens at 120. Our fixture
        // has notes 1000@100, 500@110, 300@115 (spent@120), 200@130 which
        // yields the same series as long as the 300 spend is the only spend.
        let asset = AssetId([1u8; 32]);
        // Receive 1000@100 + 500@110. At 120 spend the 500 note and create
        // change 200 (net -300). Receive 200@130.
        let notes = vec![
            lc(note(1, 1, 100, 1000, Some(1)), None),
            lc(
                note(2, 1, 110, 500, Some(1)),
                Some(SpendRecord {
                    id_note: 2,
                    account: 1,
                    height: 120,
                    value: 500,
                }),
            ),
            lc(note(3, 1, 120, 200, Some(1)), None),
            lc(note(4, 1, 130, 200, Some(1)), None),
        ];
        let expected = [
            (99, 0u128),
            (100, 1000),
            (109, 1000),
            (110, 1500),
            (119, 1500),
            (120, 1200),
            (129, 1200),
            (130, 1400),
        ];
        for (h, bal) in expected {
            let a = historical_note_selection(&notes, 1, &asset, h).unwrap();
            let b = historical_event_accounting(&notes, 1, &asset, h).unwrap();
            assert_eq!(a.balance_raw, bal, "method A at {h}");
            assert_eq!(b.balance_raw, bal, "method B at {h}");
            assert_eq!(a.balance_raw, b.balance_raw);
        }
    }

    #[test]
    fn spend_after_snapshot_is_included() {
        let asset = AssetId([1u8; 32]);
        let notes = vec![lc(
            note(1, 1, 100, 50, Some(1)),
            Some(SpendRecord {
                id_note: 1,
                account: 1,
                height: 200,
                value: 50,
            }),
        )];
        let a = historical_note_selection(&notes, 1, &asset, 150).unwrap();
        assert_eq!(a.balance_raw, 50);
        let a2 = historical_note_selection(&notes, 1, &asset, 200).unwrap();
        assert_eq!(a2.balance_raw, 0);
        let b = historical_event_accounting(&notes, 1, &asset, 150).unwrap();
        assert_eq!(b.balance_raw, 50);
    }

    #[test]
    fn receive_after_snapshot_excluded() {
        let asset = AssetId([1u8; 32]);
        let notes = vec![lc(note(1, 1, 100, 50, Some(1)), None)];
        let a = historical_note_selection(&notes, 1, &asset, 99).unwrap();
        assert_eq!(a.balance_raw, 0);
        assert_eq!(a.eligible_note_count, 0);
    }

    #[test]
    fn spend_in_snapshot_block_excluded() {
        let asset = AssetId([1u8; 32]);
        let notes = vec![lc(
            note(1, 1, 100, 50, Some(1)),
            Some(SpendRecord {
                id_note: 1,
                account: 1,
                height: 150,
                value: 50,
            }),
        )];
        let a = historical_note_selection(&notes, 1, &asset, 150).unwrap();
        assert_eq!(a.balance_raw, 0, "spent in snapshot block is excluded");
    }

    #[test]
    fn locked_notes_still_count_historically() {
        let asset = AssetId([1u8; 32]);
        let mut n = note(1, 1, 100, 50, Some(1));
        n.locked = true;
        let notes = vec![lc(n, None)];
        let a = historical_note_selection(&notes, 1, &asset, 100).unwrap();
        assert_eq!(a.balance_raw, 50);
    }

    #[test]
    fn multi_asset_and_account_isolation() {
        let a1 = AssetId([1u8; 32]);
        let a2 = AssetId([2u8; 32]);
        let notes = vec![
            lc(note(1, 1, 10, 100, Some(1)), None),
            lc(note(2, 1, 10, 200, Some(2)), None),
            lc(note(3, 2, 10, 400, Some(1)), None),
            lc(note(4, 1, 10, 8, None), None), // ZEC
        ];
        assert_eq!(
            historical_note_selection(&notes, 1, &a1, 10)
                .unwrap()
                .balance_raw,
            100
        );
        assert_eq!(
            historical_note_selection(&notes, 1, &a2, 10)
                .unwrap()
                .balance_raw,
            200
        );
        assert_eq!(
            historical_note_selection(&notes, 2, &a1, 10)
                .unwrap()
                .balance_raw,
            400
        );
        assert_eq!(
            historical_note_selection(&notes, 1, &AssetId::zec(), 10)
                .unwrap()
                .balance_raw,
            8
        );
    }

    #[test]
    fn self_transfer_net_balance() {
        // Spend 100, create change 70 and a self-receive 30 in same tx at 200.
        let asset = AssetId([1u8; 32]);
        let notes = vec![
            lc(
                note(1, 1, 100, 100, Some(1)),
                Some(SpendRecord {
                    id_note: 1,
                    account: 1,
                    height: 200,
                    value: 100,
                }),
            ),
            lc(note(2, 1, 200, 70, Some(1)), None),
            lc(note(3, 1, 200, 30, Some(1)), None),
        ];
        for h in [199, 200] {
            let a = historical_note_selection(&notes, 1, &asset, h).unwrap();
            let b = historical_event_accounting(&notes, 1, &asset, h).unwrap();
            let expected = if h == 199 { 100 } else { 100 };
            assert_eq!(a.balance_raw, expected, "A at {h}");
            assert_eq!(b.balance_raw, expected, "B at {h}");
        }
    }

    #[test]
    fn complete_spend_then_zero_then_reissue() {
        let asset = AssetId([1u8; 32]);
        let notes = vec![
            lc(
                note(1, 1, 100, 50, Some(1)),
                Some(SpendRecord {
                    id_note: 1,
                    account: 1,
                    height: 150,
                    value: 50,
                }),
            ),
            lc(note(2, 1, 200, 25, Some(1)), None),
        ];
        assert_eq!(
            historical_note_selection(&notes, 1, &asset, 150)
                .unwrap()
                .balance_raw,
            0
        );
        assert_eq!(
            historical_note_selection(&notes, 1, &asset, 199)
                .unwrap()
                .balance_raw,
            0
        );
        assert_eq!(
            historical_note_selection(&notes, 1, &asset, 200)
                .unwrap()
                .balance_raw,
            25
        );
    }

    #[test]
    fn rejects_invalid_note_amount() {
        let asset = AssetId([1u8; 32]);
        let mut n = note(1, 1, 100, 0, Some(1));
        n.value = MAX_NOTE_VALUE + 1;
        let notes = vec![lc(n, None)];
        assert!(historical_note_selection(&notes, 1, &asset, 100).is_err());
    }

    #[test]
    fn both_methods_agree_on_mixed_history() {
        let asset = AssetId([7u8; 32]);
        let notes = vec![
            lc(note(1, 1, 10, 1000, Some(7)), None),
            lc(
                note(2, 1, 20, 400, Some(7)),
                Some(SpendRecord {
                    id_note: 2,
                    account: 1,
                    height: 30,
                    value: 400,
                }),
            ),
            lc(note(3, 1, 25, 10, Some(7)), None),
            lc(note(4, 1, 40, 5, Some(7)), None),
        ];
        for h in 0..50 {
            let r = reconstruct_historical_balance(&notes, 1, &asset, h).unwrap();
            assert!(r.matches, "methods disagree at {h}: {r:?}");
        }
    }

    #[test]
    fn series_uses_event_heights_only() {
        let asset = AssetId([1u8; 32]);
        let notes = vec![
            lc(note(1, 1, 100, 10, Some(1)), None),
            lc(
                note(2, 1, 110, 5, Some(1)),
                Some(SpendRecord {
                    id_note: 2,
                    account: 1,
                    height: 120,
                    value: 5,
                }),
            ),
        ];
        let series = historical_balance_series(&notes, 1, &asset, 90, 130).unwrap();
        let heights: Vec<u32> = series.iter().map(|p| p.height).collect();
        assert_eq!(heights, vec![90, 100, 110, 120, 130]);
        assert_eq!(series[0].balance_raw, 0);
        assert_eq!(series[1].balance_raw, 10);
        assert_eq!(series[2].balance_raw, 15);
        assert_eq!(series[3].balance_raw, 10);
        assert_eq!(series[4].balance_raw, 10);
    }
}
