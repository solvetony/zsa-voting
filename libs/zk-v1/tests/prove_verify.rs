use pasta_curves::{group::ff::PrimeField, pallas};
use zsa_zk_v1::{
    merkle_root, prove_asset_balance, verify_asset_balance, BalanceWitness, PublicInputs,
};

#[test]
fn verify_rejects_empty_proof() {
    let public = PublicInputs {
        weight_raw: "60".into(),
        snapshot_root: "00".repeat(32),
        context_hash: "07".repeat(32),
        note_count: "1".into(),
        note_set_root: "00".repeat(32),
    };
    assert!(verify_asset_balance("00", &public).is_err());
}

#[test]
fn prove_then_verify_roundtrip() {
    let leaf = pallas::Base::from(7u64);
    let path: Vec<(pallas::Base, bool)> = (0..16)
        .map(|i| (pallas::Base::from(100 + i), i % 2 == 1))
        .collect();
    let root = merkle_root(leaf, &path);

    let w = BalanceWitness {
        values: vec![30, 20, 10, 0],
        leaves: vec![{
            let mut b = [0u8; 32];
            b.copy_from_slice(&leaf.to_repr());
            b
        }],
        paths: vec![path
            .iter()
            .map(|(sib, right)| {
                let mut b = [0u8; 32];
                b.copy_from_slice(&sib.to_repr());
                (hex::encode(b), *right)
            })
            .collect()],
        snapshot_root: hex::encode(root.to_repr()),
        asset_base: "09".repeat(32),
        proposal_id: "prop-1".into(),
        choice: 0,
        snapshot_height: 279516,
        note_count: 3,
        note_set_root: "11".repeat(32),
    };

    let out = prove_asset_balance(&w).expect("prove");
    assert_eq!(out.weight_raw, 60);
    let public = PublicInputs {
        weight_raw: out.weight_raw.to_string(),
        snapshot_root: out.public_inputs[1].clone(),
        context_hash: out.public_inputs[2].clone(),
        note_count: out.note_count.to_string(),
        note_set_root: out.note_set_root.clone(),
    };
    verify_asset_balance(&out.proof, &public).expect("verify");
}

#[test]
fn merkle_path_matches_host_root() {
    let leaf = pallas::Base::from(7u64);
    let path: Vec<(pallas::Base, bool)> = (0..16)
        .map(|i| (pallas::Base::from(100 + i), i % 2 == 1))
        .collect();
    let root = merkle_root(leaf, &path);
    assert_ne!(root, pallas::Base::zero());
    assert_eq!(root, merkle_root(leaf, &path));
}
