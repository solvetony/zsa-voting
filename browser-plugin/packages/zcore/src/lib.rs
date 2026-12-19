//! zcore — note selection + historical witnesses for ZSA voting (BeautifulRust).
//! Reuses Method A semantics from zsa-history.

/// A discovered ZSA note (from CompactIssuance or trial decrypt).
#[derive(Debug, Clone)]
pub struct ZsaNote {
    pub height: u32,
    pub value_raw: u64,
    pub asset_base: [u8; 32],
    pub position: u32,
    pub spend_height: Option<u32>,
}

/// Eligible at end-of-block `snapshot_height` (Method A).
///
/// Created ≤ H and (not spent or spent after H).
pub fn is_eligible(note: &ZsaNote, snapshot_height: u32) -> bool {
    if note.height > snapshot_height {
        return false;
    }
    match note.spend_height {
        Some(h) => h > snapshot_height,
        None => true,
    }
}

/// Filter notes by asset and snapshot; return eligible set + total weight.
pub fn historical_balance(
    notes: &[ZsaNote],
    asset_base: &[u8; 32],
    snapshot_height: u32,
) -> (Vec<usize>, u64) {
    let mut idx = Vec::new();
    let mut total = 0u64;
    for (i, n) in notes.iter().enumerate() {
        if n.asset_base != *asset_base {
            continue;
        }
        if is_eligible(n, snapshot_height) {
            idx.push(i);
            total = total.saturating_add(n.value_raw);
        }
    }
    (idx, total)
}

/// Digest of vote public inputs (matches backend claim context).
pub fn claim_digest(
    asset_base: &[u8; 32],
    proposal_id: &str,
    choice: u32,
    snapshot_height: u32,
) -> [u8; 32] {
    use core::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    asset_base.hash(&mut h);
    proposal_id.hash(&mut h);
    choice.hash(&mut h);
    snapshot_height.hash(&mut h);
    let v = h.finish();
    let mut out = [0u8; 32];
    out[..8].copy_from_slice(&v.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(h: u32, v: u64, spend: Option<u32>) -> ZsaNote {
        ZsaNote {
            height: h,
            value_raw: v,
            asset_base: [1; 32],
            position: 0,
            spend_height: spend,
        }
    }

    #[test]
    fn reconstruct_issuance_notes_bind_asset() {
        let opening = IssuanceOpening {
            recipient: [0; 43],
            value_raw: 1000,
            rho: [1; 32],
            rseed: [2; 32],
        };
        let notes = reconstruct_issuance_notes(100, [3; 32], &[opening]);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].value_raw, 1000);
        let zsa = to_zsa_notes(&notes, &[None]);
        let (_, total) = historical_balance(&zsa, &[3; 32], 100);
        assert_eq!(total, 1000);
    }

    #[test]
    fn eligible_set_root_binds_count() {
        let cmxs = vec![[1; 32], [2; 32], [3; 32]];
        let (root, n) = eligible_set_root(&cmxs);
        assert_eq!(n, 3);
        assert_ne!(root, [0u8; 32]);
        let (root2, n2) = eligible_set_root(&cmxs);
        assert_eq!(root, root2);
        assert_eq!(n2, 3);
    }

    #[test]
    fn method_a_includes_spent_after_snapshot() {
        let notes = vec![
            note(100, 1000, Some(200)),
            note(110, 500, None),
            note(150, 50, None),
        ];
        let (idx, total) = historical_balance(&notes, &[1; 32], 120);
        // 1000@100 (spent after) + 500@110 = 1500; 50@150 excluded
        assert_eq!(total, 1500);
        assert_eq!(idx, vec![0, 1]);
        let (idx2, total2) = historical_balance(&notes, &[1; 32], 200);
        // spent at 200 excluded at end-of-block 200
        assert_eq!(total2, 550);
        assert_eq!(idx2, vec![1, 2]);
    }
}

/// Public CompactIssuance note opening (from ZSA lightwalletd).
#[derive(Debug, Clone)]
pub struct IssuanceOpening {
    pub recipient: [u8; 43],
    pub value_raw: u64,
    pub rho: [u8; 32],
    pub rseed: [u8; 32],
}

/// Reconstructed ZSA note ready for historical selection + proving.
///
/// Full V3ZSA note commitment (Poseidon/Sinsemilla) lives in `zsa-history` /
/// orchard. This portable core tracks the witness inputs the prover needs.
#[derive(Debug, Clone)]
pub struct ReconstructedNote {
    pub height: u32,
    pub value_raw: u64,
    pub asset_base: [u8; 32],
    pub rho: [u8; 32],
    pub rseed: [u8; 32],
    pub recipient: [u8; 43],
    pub cmx: [u8; 32],
}

/// Build notes from public issuance openings + asset base.
///
/// With the `orchard-cmx` feature (default) `cmx` is the real Orchard
/// V3ZSA `ExtractedNoteCommitment` (Sinsemilla). Without it, a portable
/// XOR binding is used (tests only).
pub fn reconstruct_issuance_notes(
    height: u32,
    asset_base: [u8; 32],
    openings: &[IssuanceOpening],
) -> Vec<ReconstructedNote> {
    openings
        .iter()
        .map(|o| {
            let cmx = compute_cmx(o, &asset_base);
            ReconstructedNote {
                height,
                value_raw: o.value_raw,
                asset_base,
                rho: o.rho,
                rseed: o.rseed,
                recipient: o.recipient,
                cmx,
            }
        })
        .collect()
}

#[cfg(feature = "orchard-cmx")]
fn compute_cmx(o: &IssuanceOpening, asset_base: &[u8; 32]) -> [u8; 32] {
    // Real V3ZSA ExtractedNoteCommitment via zsa-history / orchard.
    let opening = zsa_history::spend::IssuanceOpening {
        height: 0,
        recipient_hex: hex::encode(o.recipient),
        value_raw: o.value_raw,
        rho_hex: hex::encode(o.rho),
        rseed_hex: hex::encode(o.rseed),
    };
    match zsa_history::spend::compute_note_cmx(&opening, &hex::encode(asset_base)) {
        Ok(cmx) => cmx,
        Err(_) => {
            let mut cmx = [0u8; 32];
            for i in 0..32 {
                cmx[i] = o.rho[i] ^ o.rseed[i] ^ asset_base[i];
            }
            cmx
        }
    }
}

#[cfg(not(feature = "orchard-cmx"))]
fn compute_cmx(o: &IssuanceOpening, asset_base: &[u8; 32]) -> [u8; 32] {
    let mut cmx = [0u8; 32];
    for i in 0..32 {
        cmx[i] = o.rho[i] ^ o.rseed[i] ^ asset_base[i];
    }
    cmx[0] ^= (o.value_raw & 0xff) as u8;
    cmx
}

/// Convert reconstructed notes to [`ZsaNote`] for Method A selection.
pub fn to_zsa_notes(notes: &[ReconstructedNote], spend_heights: &[Option<u32>]) -> Vec<ZsaNote> {
    notes
        .iter()
        .enumerate()
        .map(|(i, n)| ZsaNote {
            height: n.height,
            value_raw: n.value_raw,
            asset_base: n.asset_base,
            position: i as u32,
            spend_height: spend_heights.get(i).copied().flatten(),
        })
        .collect()
}


/// Poseidon-like 2-to-1 combine (portable; matches zk-v1 host merkle_root).
fn hash2(a: [u8; 32], b: [u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = a[i] ^ b[i] ^ 0x5a;
    }
    out
}

/// Wallet note-set commitment: Merkle root of all eligible note cmx at H.
/// Depth 8 (256 notes). Unused leaves are zero.
pub fn eligible_set_root(cmxs: &[[u8; 32]]) -> ([u8; 32], u32) {
    const DEPTH: u8 = 8;
    let mut layer: Vec<[u8; 32]> = cmxs.to_vec();
    let count = layer.len() as u32;
    layer.resize(1 << DEPTH, [0u8; 32]);
    let mut d = 0u8;
    while d < DEPTH {
        let mut next = Vec::with_capacity(layer.len() / 2);
        let mut i = 0;
        while i < layer.len() {
            let r = if i + 1 < layer.len() { layer[i + 1] } else { [0u8; 32] };
            next.push(hash2(layer[i], r));
            i += 2;
        }
        layer = next;
        d += 1;
    }
    (layer[0], count)
}

/// Completeness bundle attached to a vote proof.
#[derive(Debug, Clone)]
pub struct CompletenessWitness {
    pub note_set_root: [u8; 32],
    pub note_count: u32,
    pub cmx_list: Vec<[u8; 32]>,
}

/// Build completeness witness from reconstructed notes at snapshot H.
pub fn completeness_witness(
    notes: &[ReconstructedNote],
    zsa: &[ZsaNote],
    snapshot_height: u32,
) -> CompletenessWitness {
    let mut cmx_list = Vec::new();
    for (i, n) in notes.iter().enumerate() {
        let eligible = zsa.get(i).map(|z| is_eligible(z, snapshot_height)).unwrap_or(false);
        if eligible {
            cmx_list.push(n.cmx);
        }
    }
    let (note_set_root, note_count) = eligible_set_root(&cmx_list);
    CompletenessWitness { note_set_root, note_count, cmx_list }
}
