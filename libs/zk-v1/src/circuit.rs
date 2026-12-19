//! Halo2 circuit: historical ZSA voting weight + Poseidon Merkle (zk-v1).
//!
//! Public instances: [0] weight_raw, [1] snapshot_root, [2] context_hash

use halo2_gadgets::poseidon::{
    primitives as poseidon,
    primitives::{ConstantLength, P128Pow5T3},
    Hash as PoseidonHash, Pow5Chip, Pow5Config,
};
use halo2_proofs::{
    circuit::{Layouter, SimpleFloorPlanner, Value},
    plonk::{Advice, Circuit, Column, ConstraintSystem, Error, Instance, Selector},
    poly::Rotation,
};
use pasta_curves::{group::ff::PrimeField, pallas};

use crate::{MERKLE_DEPTH, MAX_NOTES};

#[derive(Clone, Debug)]
pub struct BalanceConfig {
    advice: [Column<Advice>; 5],
    instance: Column<Instance>,
    q_sum: Selector,
    q_swap: Selector,
    poseidon: Pow5Config<pallas::Base, 3, 2>,
}

#[derive(Clone, Debug)]
pub struct BalanceVoteCircuit {
    pub values: Vec<u64>,
    pub note_leaf: pallas::Base,
    pub note_path: Vec<(pallas::Base, bool)>,
    pub snapshot_root: pallas::Base,
    pub context_hash: pallas::Base,
    pub note_count: pallas::Base,
    pub note_set_root: pallas::Base,
}

impl BalanceVoteCircuit {
    pub fn weight(&self) -> u64 {
        self.values.iter().copied().sum()
    }
}

impl Circuit<pallas::Base> for BalanceVoteCircuit {
    type Config = BalanceConfig;
    type FloorPlanner = SimpleFloorPlanner;

    fn without_witnesses(&self) -> Self {
        Self {
            values: vec![0; MAX_NOTES],
            note_leaf: pallas::Base::zero(),
            note_path: vec![(pallas::Base::zero(), false); MERKLE_DEPTH],
            snapshot_root: pallas::Base::zero(),
            context_hash: pallas::Base::zero(),
            note_count: pallas::Base::zero(),
            note_set_root: pallas::Base::zero(),
        }
    }

    fn configure(meta: &mut ConstraintSystem<pallas::Base>) -> Self::Config {
        let advice = [
            meta.advice_column(),
            meta.advice_column(),
            meta.advice_column(),
            meta.advice_column(),
            meta.advice_column(),
        ];
        for col in &advice {
            meta.enable_equality(*col);
        }
        let instance = meta.instance_column();
        meta.enable_equality(instance);
        let q_sum = meta.selector();
        let q_swap = meta.selector();

        meta.create_gate("sum_values", |meta| {
            let q = meta.query_selector(q_sum);
            let v0 = meta.query_advice(advice[0], Rotation::cur());
            let v1 = meta.query_advice(advice[1], Rotation::cur());
            let v2 = meta.query_advice(advice[2], Rotation::cur());
            let v3 = meta.query_advice(advice[3], Rotation::cur());
            let s = meta.query_advice(advice[4], Rotation::cur());
            vec![q * (v0 + v1 + v2 + v3 - s)]
        });

        meta.create_gate("merkle_swap", |meta| {
            let q = meta.query_selector(q_swap);
            let bit = meta.query_advice(advice[0], Rotation::cur());
            let cur = meta.query_advice(advice[1], Rotation::cur());
            let sib = meta.query_advice(advice[2], Rotation::cur());
            let left = meta.query_advice(advice[3], Rotation::cur());
            let right = meta.query_advice(advice[4], Rotation::cur());
            let one = halo2_proofs::plonk::Expression::Constant(pallas::Base::one());
            let bool_ok = bit.clone() * bit.clone() - bit.clone();
            let want_left =
                cur.clone() * (one.clone() - bit.clone()) + sib.clone() * bit.clone();
            let want_right = cur * bit.clone() + sib * (one - bit.clone());
            vec![
                q.clone() * bool_ok,
                q.clone() * (left - want_left),
                q * (right - want_right),
            ]
        });

        let rc_a: [halo2_proofs::plonk::Column<halo2_proofs::plonk::Fixed>; 3] = core::array::from_fn(|_| meta.fixed_column());
        meta.enable_constant(rc_a[0]);
        let rc_b: [halo2_proofs::plonk::Column<halo2_proofs::plonk::Fixed>; 3] = core::array::from_fn(|_| meta.fixed_column());
        let poseidon = Pow5Chip::configure::<poseidon::P128Pow5T3>(
            meta,
            [advice[0], advice[1], advice[2]],
            advice[3],
            rc_a,
            rc_b,
        );

        BalanceConfig {
            advice,
            instance,
            q_sum,
            q_swap,
            poseidon,
        }
    }

    fn synthesize(
        &self,
        config: Self::Config,
        mut layouter: impl Layouter<pallas::Base>,
    ) -> Result<(), Error> {
        let weight = self.weight();

        let (weight_cell, root_cell, ctx_cell, ncount_cell, setroot_cell) = layouter.assign_region(
            || "public",
            |mut region| {
                let w = region.assign_advice(
                    || "weight",
                    config.advice[0],
                    0,
                    || Value::known(pallas::Base::from(weight)),
                )?;
                let r = region.assign_advice(
                    || "root",
                    config.advice[1],
                    0,
                    || Value::known(self.snapshot_root),
                )?;
                let c = region.assign_advice(
                    || "ctx",
                    config.advice[2],
                    0,
                    || Value::known(self.context_hash),
                )?;
                let n = region.assign_advice(
                    || "ncount",
                    config.advice[3],
                    0,
                    || Value::known(self.note_count),
                )?;
                let s = region.assign_advice(
                    || "setroot",
                    config.advice[4],
                    0,
                    || Value::known(self.note_set_root),
                )?;
                Ok((w, r, c, n, s))
            },
        )?;
        layouter.constrain_instance(weight_cell.cell(), config.instance, 0)?;
        layouter.constrain_instance(root_cell.cell(), config.instance, 1)?;
        layouter.constrain_instance(ctx_cell.cell(), config.instance, 2)?;
        layouter.constrain_instance(ncount_cell.cell(), config.instance, 3)?;
        layouter.constrain_instance(setroot_cell.cell(), config.instance, 4)?;

        layouter.assign_region(
            || "sum",
            |mut region| {
                config.q_sum.enable(&mut region, 0)?;
                for (i, value) in self.values.iter().enumerate().take(MAX_NOTES) {
                    region.assign_advice(
                        || format!("v{i}"),
                        config.advice[i],
                        0,
                        || Value::known(pallas::Base::from(*value)),
                    )?;
                }
                region.assign_advice(
                    || "sum",
                    config.advice[4],
                    0,
                    || Value::known(pallas::Base::from(weight)),
                )?;
                Ok(())
            },
        )?;

        // Poseidon Merkle path (chained): current -> swap -> hash -> next current
        let mut current_cell = layouter.assign_region(
            || "leaf",
            |mut region| {
                region.assign_advice(
                    || "leaf",
                    config.advice[1],
                    0,
                    || Value::known(self.note_leaf),
                )
            },
        )?;

        for (level, (sib, is_right)) in self.note_path.iter().take(MERKLE_DEPTH).enumerate() {
            let bit = if *is_right {
                pallas::Base::one()
            } else {
                pallas::Base::zero()
            };
            // Host-side expected values for this level (used only for assignment).
            let cur_v = if level == 0 {
                self.note_leaf
            } else {
                // recompute host chain to assign
                let mut acc = self.note_leaf;
                for (s, r) in self.note_path.iter().take(level) {
                    let (l, rr) = if *r { (*s, acc) } else { (acc, *s) };
                    acc = crate::poseidon::hash2(l, rr);
                }
                acc
            };
            let left_v = if *is_right { *sib } else { cur_v };
            let right_v = if *is_right { cur_v } else { *sib };
            let (left_cell, right_cell, cur_cell_out) = layouter.assign_region(
                || format!("swap{level}"),
                |mut region| {
                    config.q_swap.enable(&mut region, 0)?;
                    region.assign_advice(|| "bit", config.advice[0], 0, || Value::known(bit))?;
                    let cur = region.assign_advice(
                        || "cur",
                        config.advice[1],
                        0,
                        || Value::known(cur_v),
                    )?;
                    region.assign_advice(|| "sib", config.advice[2], 0, || Value::known(*sib))?;
                    let l = region.assign_advice(
                        || "left",
                        config.advice[3],
                        0,
                        || Value::known(left_v),
                    )?;
                    let r = region.assign_advice(
                        || "right",
                        config.advice[4],
                        0,
                        || Value::known(right_v),
                    )?;
                    Ok((l, r, cur))
                },
            )?;
            // In-circuit chain: previous Poseidon output == this level's `cur`.
            if level > 0 {
                let prev = current_cell.clone();
                layouter.assign_region(
                    || format!("link{level}"),
                    |mut region| {
                        region.constrain_equal(prev.cell(), cur_cell_out.cell())
                    },
                )?;
            }
            current_cell = {
                let chip = Pow5Chip::construct(config.poseidon.clone());
                let hasher = PoseidonHash::<
                    pallas::Base,
                    _,
                    poseidon::P128Pow5T3,
                    ConstantLength<2>,
                    3,
                    2,
                >::init(chip, layouter.namespace(|| format!("init{level}")))?;
                hasher.hash(
                    layouter.namespace(|| format!("hash{level}")),
                    [left_cell, right_cell],
                )?
            };
        }

        // Bind computed root to public snapshot_root
        layouter.constrain_instance(current_cell.cell(), config.instance, 1)?;

        Ok(())
    }
}

pub fn base_from_bytes(bytes: &[u8; 32]) -> pallas::Base {
    pallas::Base::from_repr(*bytes).unwrap_or(pallas::Base::zero())
}
