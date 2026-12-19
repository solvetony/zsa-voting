//! Prove a historical ZSA voting weight (zk-v1).

use halo2_proofs::{
    pasta::{vesta, EqAffine},
    plonk::{create_proof, keygen_pk, keygen_vk},
    poly::commitment::Params,
    transcript::{Blake2bWrite, Challenge255},
};
use rand::rngs::SysRng;
use rand_core::UnwrapErr;
use pasta_curves::{group::ff::PrimeField, pallas};


use crate::{
    circuit::{base_from_bytes, BalanceVoteCircuit},
    poseidon::{context_hash, merkle_root},
    MAX_NOTES, MERKLE_DEPTH,
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceWitness {
    pub values: Vec<u64>,
    pub leaves: Vec<[u8; 32]>,
    pub paths: Vec<Vec<(String, bool)>>,
    pub snapshot_root: String,
    pub asset_base: String,
    pub proposal_id: String,
    pub choice: u32,
    pub snapshot_height: u32,
    /// Number of eligible notes in this proof (completeness witness).
    #[serde(default)]
    pub note_count: u32,
    /// Merkle root of ALL eligible notes (wallet note-set commitment).
    #[serde(default)]
    pub note_set_root: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProveOutput {
    pub proof: String,
    pub public_inputs: Vec<String>,
    pub weight_raw: u64,
    pub note_count: u64,
    pub note_set_root: String,
}

fn parse32(s: &str) -> [u8; 32] {
    let raw = hex::decode(s.trim_start_matches("0x")).unwrap_or_default();
    let mut out = [0u8; 32];
    let n = raw.len().min(32);
    out[..n].copy_from_slice(&raw[..n]);
    out
}

pub fn prove_asset_balance(w: &BalanceWitness) -> Result<ProveOutput, String> {
    let mut values = w.values.clone();
    values.resize(MAX_NOTES, 0);
    let weight: u64 = values.iter().sum();

    let snapshot_root = base_from_bytes(&parse32(&w.snapshot_root));
    let ctx = context_hash(
        &parse32(&w.asset_base),
        &w.proposal_id,
        w.choice,
        w.snapshot_height,
    );

    if let (Some(leaf), Some(path)) = (w.leaves.first(), w.paths.first()) {
        let path_b: Vec<(pallas::Base, bool)> = path
            .iter()
            .map(|(s, r)| (base_from_bytes(&parse32(s)), *r))
            .collect();
        let root = merkle_root(base_from_bytes(leaf), &path_b);
        if root != snapshot_root {
            return Err("witness root does not match snapshot_root".into());
        }
    }

    let mut note_leaf = pallas::Base::zero();
    let mut note_path = vec![(pallas::Base::zero(), false); MERKLE_DEPTH];
    if let Some(leaf) = w.leaves.first() {
        note_leaf = base_from_bytes(leaf);
    }
    if let Some(path) = w.paths.first() {
        note_path = path
            .iter()
            .map(|(s, r)| (base_from_bytes(&parse32(s)), *r))
            .collect();
        note_path.resize(MERKLE_DEPTH, (pallas::Base::zero(), false));
    }
    let note_count = values.iter().filter(|v| **v > 0).count() as u64;
    let circuit = BalanceVoteCircuit {
        values,
        note_leaf,
        note_path,
        snapshot_root,
        context_hash: ctx,
        note_count: pallas::Base::from(note_count),
        note_set_root: base_from_bytes(&parse32(&w.note_set_root)),
    };

    const K: u32 = 11;
    let params: Params<EqAffine> = Params::new(K);
    let vk = keygen_vk(&params, &circuit).map_err(|e| format!("vk: {e:?}"))?;
    let pk = keygen_pk(&params, vk, &circuit).map_err(|e| format!("pk: {e:?}"))?;

    let public = [
        pallas::Base::from(weight),
        snapshot_root,
        ctx,
        pallas::Base::from(note_count),
        base_from_bytes(&parse32(&w.note_set_root)),
    ];
    let mut transcript = Blake2bWrite::<_, EqAffine, Challenge255<_>>::init(vec![]);
    create_proof(
        &params,
        &pk,
        &[circuit],
        &[&[&public]],
        UnwrapErr(SysRng),
        &mut transcript,
    )
    .map_err(|e| format!("prove: {e:?}"))?;
    let proof = transcript.finalize();

    Ok(ProveOutput {
        proof: hex::encode(&proof),
        public_inputs: public.iter().map(|b| hex::encode(b.to_repr())).collect(),
        weight_raw: weight,
        note_count,
        note_set_root: w.note_set_root.clone(),
    })
}
