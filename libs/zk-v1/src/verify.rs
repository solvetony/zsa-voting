//! Verify a zk-v1 historical balance proof.

use halo2_proofs::{
    pasta::{vesta, EqAffine},
    plonk::{keygen_vk, verify_proof, SingleVerifier},
    poly::commitment::Params,
    transcript::{Blake2bRead, Challenge255},
};
use pasta_curves::{group::ff::PrimeField, pallas};

use crate::circuit::{base_from_bytes, BalanceVoteCircuit};
use crate::MAX_NOTES;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicInputs {
    pub weight_raw: String,
    pub snapshot_root: String,
    pub context_hash: String,
    #[serde(default)]
    pub note_count: String,
    #[serde(default)]
    pub note_set_root: String,
}

#[derive(Debug, thiserror::Error)]
pub enum VerifyError {
    #[error("invalid proof encoding")]
    Encoding,
    #[error("verification failed: {0}")]
    Rejected(String),
}

fn parse32(s: &str) -> [u8; 32] {
    let raw = hex::decode(s.trim_start_matches("0x")).unwrap_or_default();
    let mut out = [0u8; 32];
    let n = raw.len().min(32);
    out[..n].copy_from_slice(&raw[..n]);
    out
}

pub fn verify_asset_balance(proof_hex: &str, public: &PublicInputs) -> Result<(), VerifyError> {
    let proof = hex::decode(proof_hex).map_err(|_| VerifyError::Encoding)?;
    let weight = public
        .weight_raw
        .parse::<u64>()
        .map_err(|_| VerifyError::Encoding)?;
    let root = base_from_bytes(&parse32(&public.snapshot_root));
    let ctx = base_from_bytes(&parse32(&public.context_hash));

    let note_count = public
        .note_count
        .parse::<u64>()
        .map_err(|_| VerifyError::Encoding)?;
    let circuit = BalanceVoteCircuit {
        values: vec![0; MAX_NOTES],
        note_leaf: pallas::Base::zero(),
        note_path: vec![(pallas::Base::zero(), false); crate::MERKLE_DEPTH],
        snapshot_root: pallas::Base::zero(),
        context_hash: pallas::Base::zero(),
        note_count: pallas::Base::from(note_count),
        note_set_root: base_from_bytes(&parse32(&public.note_set_root)),
    };
    let params: Params<EqAffine> = Params::new(11);
    let vk = keygen_vk(&params, &circuit).map_err(|e| VerifyError::Rejected(format!("{e:?}")))?;

    let public_inputs = [
        pallas::Base::from(weight),
        root,
        ctx,
        pallas::Base::from(note_count),
        base_from_bytes(&parse32(&public.note_set_root)),
    ];
    let mut proof_reader = proof.as_slice();
    let mut transcript = Blake2bRead::<_, EqAffine, Challenge255<_>>::init(&mut proof_reader);
    let strategy = SingleVerifier::new(&params);
    verify_proof(
        &params,
        &vk,
        strategy,
        &[&[&public_inputs]],
        &mut transcript,
    )
    .map_err(|e| VerifyError::Rejected(format!("{e:?}")))
}
