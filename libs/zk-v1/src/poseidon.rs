//! Poseidon (P128Pow5T3) helpers matching the Halo2 gadget.

use halo2_gadgets::poseidon::{
    primitives as poseidon,
    primitives::{ConstantLength, P128Pow5T3 as Spec},
};
use pasta_curves::{group::ff::PrimeField, pallas};

/// Poseidon hash of 2 elements (Merkle combine).
pub fn hash2(left: pallas::Base, right: pallas::Base) -> pallas::Base {
    poseidon::Hash::<pallas::Base, Spec, ConstantLength<2>, 3, 2>::init().hash([left, right])
}

/// Domain-separated context hash: H(assetBase, proposalId, choice, height).
pub fn context_hash(
    asset_base: &[u8; 32],
    proposal_id: &str,
    choice: u32,
    snapshot_height: u32,
) -> pallas::Base {
    let asset = pallas::Base::from_repr(*asset_base).unwrap_or(pallas::Base::zero());
    let prop = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        proposal_id.hash(&mut h);
        pallas::Base::from(h.finish())
    };
    let choice_f = pallas::Base::from(choice as u64);
    let height_f = pallas::Base::from(snapshot_height as u64);
    // H(H(asset, prop), H(choice, height))
    let a = hash2(asset, prop);
    let b = hash2(choice_f, height_f);
    hash2(a, b)
}

/// Poseidon Merkle root (LSB-first position bits).
pub fn merkle_root(leaf: pallas::Base, path: &[(pallas::Base, bool)]) -> pallas::Base {
    let mut acc = leaf;
    for (sib, is_right) in path {
        let (l, r) = if *is_right { (*sib, acc) } else { (acc, *sib) };
        acc = hash2(l, r);
    }
    acc
}
