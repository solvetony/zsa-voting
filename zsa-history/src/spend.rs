//! Orchard witness spend of a ZSA note.

use crate::error::{HistoryError, Result};
use crate::network::LwdClient;
use serde::{Deserialize, Serialize};

#[cfg(feature = "issuer")]
pub mod imp {
    use super::*;
    use crate::issuer::derive_orchard_fvk;
    use crate::network::{IssuanceNoteOpening, LeafEvent};
    use incrementalmerkletree::frontier::CommitmentTree;
    use incrementalmerkletree::witness::IncrementalWitness;
    use orchard::keys::{Diversifier, FullViewingKey, Scope};
    use orchard::note::{
        AssetBase, AssetId, ExtractedNoteCommitment, Note, NoteVersion, RandomSeed, Rho,
    };
    use orchard::value::NoteValue;
    use zcash_protocol::memo::MemoBytes;
    use orchard::issuance::auth::{IssueValidatingKey, ZSASchnorr};
    use std::str::FromStr;
    use zcash_primitives::transaction::builder::{BuildConfig, Builder, BundlePadding};
    use zcash_primitives::transaction::fees::zip317::FeeRule;
    use zcash_protocol::consensus::{BlockHeight, NetworkUpgrade};
    use zcash_protocol::value::Zatoshis;
    use zcash_transparent::address::TransparentAddress;
    use zcash_transparent::bundle::{OutPoint, TxOut};
    use zcash_transparent::builder::TransparentSigningSet;

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IssuanceOpening {
        pub height: u32,
        pub recipient_hex: String,
        pub value_raw: u64,
        pub rho_hex: String,
        pub rseed_hex: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SpendRequest {
        pub mnemonic: String,
        #[serde(default)]
        pub passphrase: String,
        #[serde(default)]
        pub account: u32,
        pub asset_base_hex: String,
        pub asset_desc_hash_hex: String,
        pub ik_hex: String,
        pub note: IssuanceOpening,
        pub pay_raw: u64,
        /// 0 = our diversifier (change), 1 = "other" (balance drop for us)
        #[serde(default = "default_pay_d")]
        pub pay_diversifier: u8,
        pub funding_utxo: String,
        pub lwd_url: String,
        #[serde(default)]
        pub dry_run: bool,
        #[serde(default)]
        pub target_height: u32,
        /// First height to scan for tree leaves (must be <= note height).
        #[serde(default)]
        pub scan_from: u32,
    }

    fn default_pay_d() -> u8 {
        1
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SpendResult {
        pub spent_value: u64,
        pub pay_raw: u64,
        pub change_raw: u64,
        pub asset_base: String,
        pub note_cmx: String,
        pub note_position: u32,
        pub nullifier: String,
        pub anchor: String,
        pub txid: Option<String>,
        pub tx_hex: String,
        pub dry_run: bool,
        pub height: u32,
    }

    fn parse_hex32(s: &str) -> Result<[u8; 32]> {
        let b = hex::decode(s.trim_start_matches("0x"))
            .map_err(|e| HistoryError::Other(format!("hex: {e}")))?;
        b.try_into()
            .map_err(|_| HistoryError::Other("expected 32 bytes".into()))
    }

    pub fn reconstruct_note(opening: &IssuanceOpening, asset_base: &AssetBase) -> Result<Note> {
        let recip: [u8; 43] = hex::decode(&opening.recipient_hex)
            .map_err(|e| HistoryError::Other(format!("recipient: {e}")))?
            .try_into()
            .map_err(|_| HistoryError::Other("recipient must be 43 bytes".into()))?;
        let addr = orchard::Address::from_raw_address_bytes(&recip)
            .into_option()
            .ok_or_else(|| HistoryError::Other("invalid recipient".into()))?;
        let rho = Rho::from_bytes(&parse_hex32(&opening.rho_hex)?)
            .into_option()
            .ok_or_else(|| HistoryError::Other("invalid rho".into()))?;
        let rseed = RandomSeed::from_bytes(parse_hex32(&opening.rseed_hex)?, &rho)
            .into_option()
            .ok_or_else(|| HistoryError::Other("invalid rseed".into()))?;
        Note::from_parts(
            addr,
            NoteValue::from_raw(opening.value_raw),
            *asset_base,
            rho,
            rseed,
            NoteVersion::V3ZSA,
        )
        .into_option()
        .ok_or_else(|| HistoryError::Other("invalid note parts".into()))
    }

    fn issuance_cmx(op: &IssuanceNoteOpening, asset_base: &AssetBase) -> Result<[u8; 32]> {
        let opening = IssuanceOpening {
            height: 0,
            recipient_hex: hex::encode(&op.recipient),
            value_raw: op.value,
            rho_hex: hex::encode(&op.rho),
            rseed_hex: hex::encode(&op.rseed),
        };
        let note = reconstruct_note(&opening, asset_base)?;
        Ok(ExtractedNoteCommitment::from(note.commitment()).to_bytes())
    }

    fn asset_base_from_hex(s: &str) -> Result<AssetBase> {
        let b = parse_hex32(s)?;
        AssetBase::from_bytes(&b)
            .into_option()
            .ok_or_else(|| HistoryError::Other("invalid asset_base".into()))
    }

    pub async fn spend_note(req: &SpendRequest) -> Result<SpendResult> {
        let network = zcash_protocol::local_consensus::LocalNetwork::new(&[
            (NetworkUpgrade::Nu6_2, BlockHeight::from_u32(1)),
            (NetworkUpgrade::Zsa, BlockHeight::from_u32(1)),
        ])
        .expect("activation order");
        let (sk, fvk) = derive_orchard_fvk(&req.mnemonic, &req.passphrase, req.account)?;
        let asset_base = asset_base_from_hex(&req.asset_base_hex)?;
        let note = reconstruct_note(&req.note, &asset_base)?;
        let our_cmx = ExtractedNoteCommitment::from(note.commitment()).to_bytes();

        // ── Merkle witness via frontier + suffix leaves ─────────────────
        let mut client = LwdClient::connect(&req.lwd_url).await?;
        let (tip, _) = client.latest_block().await?;
        let target_height = if req.target_height > 0 {
            req.target_height
        } else {
            tip
        };
        let scan_from = if req.scan_from > 0 {
            req.scan_from
        } else {
            req.note.height.saturating_sub(1).max(1)
        };
        // Checkpoint frontier just before the scan window
        let (_, frontier_hex) = client.tree_state(scan_from.saturating_sub(1)).await?;
        let mut frontier_bytes = hex::decode(frontier_hex.trim_start_matches("0x"))
            .map_err(|e| HistoryError::Other(format!("tree state: {e}")))?;
        // Some lightwalletd builds double-hex the frontier; unwrap ASCII hex.
        if frontier_bytes.len() >= 2 && frontier_bytes[0] == b'0' && frontier_bytes[1] == b'1' {
            if let Ok(s) = std::str::from_utf8(&frontier_bytes) {
                if let Ok(decoded) = hex::decode(s) {
                    if decoded.len() > frontier_bytes.len() / 2 {
                        frontier_bytes = decoded;
                    }
                }
            }
        }
        eprintln!("TREE_BYTES len={} head={}", frontier_bytes.len(), hex::encode(&frontier_bytes[..frontier_bytes.len().min(8)]));
        let frontier =
            zcash_trees::warp::legacy::CommitmentTreeFrontier::read(frontier_bytes.as_slice())
                .map_err(|e| HistoryError::Other(format!("frontier read: {e}")))?;
        let orchard_frontier = frontier.to_orchard_frontier();

        let events = client
            .orchard_leaves_in_range(scan_from, target_height)
            .await?;

        // Build a CommitmentTree from the checkpoint frontier, append suffix
        // leaves, and capture an IncrementalWitness when our cmx is inserted.
        let mut tree = CommitmentTree::<orchard::tree::MerkleHashOrchard, 32>::from_frontier(
            &orchard_frontier,
        );
        let mut witness: Option<IncrementalWitness<_, 32>> = None;
        let mut position: Option<u32> = None;
        for ev in &events {
            let cmx: [u8; 32] = match ev {
                LeafEvent::Cmx { cmx, .. } => *cmx,
                LeafEvent::IssuanceNote { note, .. } => {
                    issuance_cmx(note, &asset_base).map_err(|e| {
                        HistoryError::Other(format!("issuance cmx: {e}"))
                    })?
                }
            };
            let leaf = orchard::tree::MerkleHashOrchard::from_bytes(&cmx)
                .into_option()
                .ok_or_else(|| HistoryError::Other("bad cmx".into()))?;
            tree.append(leaf)
                .map_err(|_| HistoryError::Other("tree full".into()))?;
            if cmx == our_cmx {
                witness = Some(
                    IncrementalWitness::from_tree(tree.clone())
                        .ok_or_else(|| HistoryError::Other("empty tree witness".into()))?,
                );
                position = Some((tree.size() - 1) as u32);
            } else if let Some(w) = witness.as_mut() {
                w.append(leaf)
                    .map_err(|_| HistoryError::Other("witness append".into()))?;
            }
        }
        let mut witness =
            witness.ok_or_else(|| HistoryError::Other("note cmx not found in scanned range".into()))?;
        let position = position.unwrap();
        let imt_path = witness
            .path()
            .ok_or_else(|| HistoryError::Other("no merkle path".into()))?;
        let merkle_path = orchard::tree::MerklePath::from(imt_path);
        let anchor = merkle_path.root(ExtractedNoteCommitment::from(note.commitment()));

        // ── Build spend transaction ────────────────────────────────────
        let tsk = parse_funding_sk(&req.funding_utxo)?;
        let utxo = parse_funding_utxo(&req.funding_utxo)?;
        let tpk = secp256k1::PublicKey::from_secret_key(&tsk);
        let funding_h160 = p2pkh_h160(&tpk);

        let change_raw = req
            .note
            .value_raw
            .checked_sub(req.pay_raw)
            .ok_or_else(|| HistoryError::Other("pay exceeds note".into()))?;

        let ochange = fvk.to_ivk(Scope::External).address(Diversifier::from_bytes([0u8; 11]));
        let opay = fvk
            .to_ivk(Scope::External)
            .address(Diversifier::from_bytes([req.pay_diversifier; 11]));

        let config = BuildConfig::Standard {
            sapling_anchor: None,
            orchard_anchor: Some(anchor),
            ironwood_anchor: None,
            orchard_padding: BundlePadding::UNPADDED,
            ironwood_padding: BundlePadding::DEFAULT,
        };
        let mut builder = Builder::new(
            network,
            BlockHeight::from_u32(target_height.max(2)),
            config,
        );
        builder
            .add_orchard_spend::<std::convert::Infallible>(fvk.clone(), note, merkle_path)
            .map_err(|e| HistoryError::Other(format!("add_orchard_spend: {e:?}")))?;
        if req.pay_raw > 0 {
            builder
                .add_orchard_output_with_asset::<std::convert::Infallible>(
                    None,
                    opay,
                    Zatoshis::from_u64(req.pay_raw).unwrap(),
                    asset_base,
                    MemoBytes::empty(),
                )
                .map_err(|e| HistoryError::Other(format!("pay output: {e:?}")))?;
        }
        if change_raw > 0 {
            builder
                .add_orchard_change_output_with_asset::<std::convert::Infallible>(
                    fvk.clone(),
                    None,
                    ochange,
                    Zatoshis::from_u64(change_raw).unwrap(),
                    asset_base,
                    MemoBytes::empty(),
                )
                .map_err(|e| HistoryError::Other(format!("change output: {e:?}")))?;
        }
        builder
            .add_transparent_p2pkh_input(
                tpk,
                OutPoint::new(utxo.txid, utxo.vout),
                TxOut::new(
                    Zatoshis::from_u64(utxo.value).unwrap(),
                    utxo.script,
                ),
            )
            .map_err(|e| HistoryError::Other(format!("t-input: {e}")))?;
        let fee = builder
            .get_fee(&FeeRule::standard())
            .map_err(|e| HistoryError::Other(format!("fee: {e:?}")))?;
        let fee_raw: u64 = fee.into();
        let tchange = utxo
            .value
            .checked_sub(fee_raw)
            .ok_or_else(|| HistoryError::Other("t-utxo < fee".into()))?;
        if tchange > 0 {
            builder
                .add_transparent_output(
                    &TransparentAddress::PublicKeyHash(funding_h160),
                    Zatoshis::from_u64(tchange).unwrap(),
                )
                .map_err(|e| HistoryError::Other(format!("t-change: {e}")))?;
        }

        // PCZT pipeline
        use pczt::roles::{
            creator::Creator, io_finalizer::IoFinalizer, prover::Prover,
            signer::Signer as PcztSigner, spend_finalizer::SpendFinalizer,
            tx_extractor::TransactionExtractor,
        };
        let built = builder
            .build_for_pczt(spend_rng(), &FeeRule::standard())
            .map_err(|e| HistoryError::Other(format!("build_for_pczt: {e:?}")))?;
        let pczt = Creator::build_from_parts(built.pczt_parts)
            .map_err(|e| HistoryError::Other(format!("Creator: {e:?}")))?;
        let pczt = IoFinalizer::new(pczt)
            .finalize_io(spend_rng())
            .map_err(|e| HistoryError::Other(format!("finalize_io: {e:?}")))?;
        let mut signer = PcztSigner::new(pczt)
            .map_err(|e| HistoryError::Other(format!("Signer: {e:?}")))?;
        signer
            .sign_transparent(0, &tsk)
            .map_err(|e| HistoryError::Other(format!("sign t: {e:?}")))?;
        // sign the orchard spend
        let ask = orchard::keys::SpendAuthorizingKey::from(&sk);
        for idx in 0..8usize {
            match signer.sign_orchard(spend_rng(), idx, &ask) {
                Ok(()) => { eprintln!("signed orchard action {idx}"); break; }
                Err(e) => eprintln!("sign orchard {idx}: {e:?}"),
            }
        }
        let pczt = signer.finish();
        eprintln!("after sign actions={}", pczt.orchard().actions().len());
        for (i, a) in pczt.orchard().actions().iter().enumerate() {
            eprintln!("action {i} spend_auth_sig={:?} nf={:?}", a.spend().spend_auth_sig().is_some(), a.spend().nullifier().len());
        }
        let orchard_pk = orchard::circuit::ProvingKey::build_zsa();
        let pczt = Prover::new(pczt)
            .map_err(|e| HistoryError::Other(format!("Prover: {e:?}")))?
            .create_orchard_proof(spend_rng(), &orchard_pk)
            .map_err(|e| HistoryError::Other(format!("prove: {e:?}")))?
            .finish();
        let pczt = SpendFinalizer::new(pczt)
            .finalize_spends()
            .map_err(|e| HistoryError::Other(format!("finalize_spends: {e:?}")))?;
        let tx = TransactionExtractor::new(pczt)
            .extract(spend_rng())
            .map_err(|e| HistoryError::Other(format!("extract: {e:?}")))?;
        let mut tx_bytes = Vec::new();
        tx.write(&mut tx_bytes)
            .map_err(|e| HistoryError::Other(format!("serialize: {e}")))?;
        let txid = hex::encode(tx.txid().as_ref());

        let nf = note.nullifier(&fvk);
        Ok(SpendResult {
            spent_value: req.note.value_raw,
            pay_raw: req.pay_raw,
            change_raw,
            asset_base: req.asset_base_hex.clone(),
            note_cmx: hex::encode(our_cmx),
            note_position: position,
            nullifier: hex::encode(nf.to_bytes()),
            anchor: hex::encode(anchor.to_bytes()),
            txid: if req.dry_run { None } else { Some(txid) },
            tx_hex: hex::encode(&tx_bytes),
            dry_run: req.dry_run,
            height: target_height,
        })
    }

    fn spend_rng() -> impl rand::Rng + rand::CryptoRng + rand::SeedableRng {
        use rand::rngs::StdRng;
        use rand::{SeedableRng, TryRng};
        let mut s = [0u8; 32];
        rand::rngs::SysRng
            .try_fill_bytes(&mut s)
            .expect("os rng");
        StdRng::from_seed(s)
    }

    fn parse_funding_sk(s: &str) -> Result<secp256k1::SecretKey> {
        let wif = s.split('|').next().unwrap_or(s);
        crate::issuer::imp::decode_wif(wif)
    }

    struct FundingUtxo {
        txid: [u8; 32],
        vout: u32,
        value: u64,
        script: zcash_transparent::address::Script,
    }

    fn parse_funding_utxo(s: &str) -> Result<FundingUtxo> {
        let meta = s
            .split_once('|')
            .map(|(_, m)| m)
            .ok_or_else(|| HistoryError::Other("funding must be WIF|txid:vout:value:script".into()))?;
        let mut parts = meta.split(':');
        let txid: [u8; 32] = hex::decode(parts.next().unwrap_or_default())
            .map_err(|e| HistoryError::Other(format!("txid: {e}")))?
            .try_into()
            .map_err(|_| HistoryError::Other("txid 32 bytes".into()))?;
        let vout: u32 = parts
            .next()
            .unwrap_or("0")
            .parse()
            .map_err(|e| HistoryError::Other(format!("vout: {e}")))?;
        let value: u64 = parts
            .next()
            .unwrap_or("0")
            .parse()
            .map_err(|e| HistoryError::Other(format!("value: {e}")))?;
        let script_bytes = hex::decode(parts.next().unwrap_or_default())
            .map_err(|e| HistoryError::Other(format!("script: {e}")))?;
        let script = if script_bytes.len() == 25 && script_bytes[0] == 0x76 {
            let mut h = [0u8; 20];
            h.copy_from_slice(&script_bytes[3..23]);
            TransparentAddress::PublicKeyHash(h).script().into()
        } else {
            zcash_transparent::address::Script(zcash_script::script::Code(script_bytes))
        };
        Ok(FundingUtxo {
            txid,
            vout,
            value,
            script,
        })
    }

    /// Real Orchard V3ZSA ExtractedNoteCommitment (Sinsemilla).
    pub fn compute_note_cmx(opening: &IssuanceOpening, asset_base_hex: &str) -> Result<[u8; 32]> {
        let asset = asset_base_from_hex(asset_base_hex)?;
        let note = reconstruct_note(opening, &asset)?;
        Ok(ExtractedNoteCommitment::from(note.commitment()).to_bytes())
    }

    fn p2pkh_h160(pk: &secp256k1::PublicKey) -> [u8; 20] {
        use ripemd::Digest as _;
        use sha2::{Digest, Sha256};
        let sha = Sha256::digest(pk.serialize());
        let h = ripemd::Ripemd160::digest(sha);
        let mut out = [0u8; 20];
        out.copy_from_slice(&h);
        out
    }
}

#[cfg(feature = "issuer")]
pub use imp::{compute_note_cmx, reconstruct_note, spend_note, IssuanceOpening, SpendRequest, SpendResult};
