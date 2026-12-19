//! Minimal ZSA issuer (ZIP-227): mint a fungible asset to an Orchard address
//! while paying fees from a transparent P2PKH faucet UTXO.

use crate::error::{HistoryError, Result};
use crate::network::LwdClient;
use serde::{Deserialize, Serialize};

#[cfg(feature = "issuer")]
pub mod imp {
    use super::*;
    use bip39::Mnemonic;
    use nonempty::NonEmpty;
    use orchard::issuance::auth::{IssueAuthKey, IssueValidatingKey, ZSASchnorr};
    use orchard::issuance::compute_asset_desc_hash;
    use orchard::keys::{Diversifier, FullViewingKey, Scope, SpendingKey};
    use orchard::note::{AssetBase, AssetId};
    use orchard::value::NoteValue;
    use rand::{SeedableRng, TryRng};
    use rand::rngs::StdRng;
    use secp256k1::{PublicKey, Secp256k1, SecretKey};
    use std::str::FromStr;
    use zcash_primitives::transaction::builder::{Builder, BuildConfig};
    use zcash_primitives::transaction::fees::zip317::FeeRule;
    use zcash_primitives::transaction::zsa_builder::ZsaBuilder;
    use zcash_protocol::consensus::{BlockHeight, NetworkUpgrade};
    use zcash_protocol::local_consensus::LocalNetwork;
    use zcash_protocol::value::Zatoshis;
    use zcash_transparent::address::{Script, TransparentAddress};
    use zcash_transparent::bundle::{OutPoint, TxOut};
    use zcash_transparent::builder::SpendInfo;

    pub const COIN_TYPE_TESTNET: u32 = 1;

    fn default_true() -> bool { true }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IssueRequest {
        pub mnemonic: String,
        #[serde(default)]
        pub passphrase: String,
        #[serde(default)]
        pub account: u32,
        pub asset_name: String,
        pub amount_raw: u64,
        #[serde(default)]
        pub finalize: bool,
        /// False for re-issuance of an existing asset.
        #[serde(default = "default_true")]
        pub first_issuance: bool,
        /// Optional precomputed asset_desc_hash (re-issuance).
        pub desc_hash: Option<String>,
        /// `WIF|txid_hex:vout:value_zat:script_hex`
        pub funding_utxo: String,
        pub change_address: Option<String>,
        pub lwd_url: String,
        #[serde(default)]
        pub dry_run: bool,
        /// Builder target height (chain tip). Default 1 for dry-run key derivation.
        #[serde(default)]
        pub target_height: u32,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IssueResult {
        pub asset_desc_hash: String,
        pub asset_id: String,
        pub asset_base: String,
        pub ik: String,
        pub amount_raw: u64,
        pub orchard_address: String,
        pub funding_address: String,
        pub txid: Option<String>,
        pub tx_hex: String,
        pub dry_run: bool,
    }

    pub fn rng() -> StdRng {
        let mut s = [0u8; 32];
        rand::rngs::SysRng.try_fill_bytes(&mut s).expect("os rng");
        StdRng::from_seed(s)
    }

    fn zsa_network() -> LocalNetwork {
        LocalNetwork::new(&[
            (NetworkUpgrade::Nu6_2, BlockHeight::from_u32(1)),
            (NetworkUpgrade::Zsa, BlockHeight::from_u32(1)),
        ])
        .expect("activation order")
    }

    pub fn derive_orchard_fvk(
        mnemonic: &str,
        passphrase: &str,
        account: u32,
    ) -> Result<(SpendingKey, FullViewingKey)> {
        let m = Mnemonic::parse(mnemonic)
            .map_err(|e| HistoryError::Other(format!("invalid mnemonic: {e}")))?;
        let seed = m.to_seed(passphrase);
        let account_id = zip32::AccountId::try_from(account)
            .map_err(|_| HistoryError::Other("account id must be < 2^31".into()))?;
        let sk = SpendingKey::from_zip32_seed(&seed, COIN_TYPE_TESTNET, account_id)
            .map_err(|e| HistoryError::Other(format!("orchard zip32: {e:?}")))?;
        let fvk = FullViewingKey::from(&sk);
        Ok((sk, fvk))
    }

    pub fn orchard_address(fvk: &FullViewingKey) -> orchard::Address {
        fvk.to_ivk(Scope::External)
            .address(Diversifier::from_bytes([0u8; 11]))
    }

    pub fn issue_asset(req: &IssueRequest) -> Result<IssueResult> {
        let network = zsa_network();
        let (_, fvk) = derive_orchard_fvk(&req.mnemonic, &req.passphrase, req.account)?;
        let oaddr = orchard_address(&fvk);

        let m = Mnemonic::parse(&req.mnemonic)
            .map_err(|e| HistoryError::Other(format!("invalid mnemonic: {e}")))?;
        let seed = m.to_seed(&req.passphrase);
        let isk = IssueAuthKey::<ZSASchnorr>::from_zip32_seed(
            &seed,
            COIN_TYPE_TESTNET,
            req.account,
        )
        .map_err(|e| HistoryError::Other(format!("issuance key: {e:?}")))?;
        let ik = IssueValidatingKey::<ZSASchnorr>::from(&isk);
        let ik_bytes = ik.encode();
        let name = NonEmpty::from_slice(req.asset_name.as_bytes())
            .ok_or_else(|| HistoryError::Other("asset name must be non-empty".into()))?;
        let desc_hash = if let Some(h) = &req.desc_hash {
            let b = hex::decode(h.trim_start_matches("0x")).map_err(|e| HistoryError::Other(format!("desc_hash: {e}")))?;
            let arr: [u8; 32] = b.try_into().map_err(|_| HistoryError::Other("desc_hash must be 32 bytes".into()))?;
            arr
        } else {
            compute_asset_desc_hash(&name)
        };
        let asset_id = AssetId::new_v0(&ik, &desc_hash);
        let asset_base = AssetBase::custom(&asset_id);

        let secp = Secp256k1::new();
        let (tsk, utxo) = parse_funding(&req.funding_utxo)?;
        let tpk = PublicKey::from_secret_key(&tsk);
        let pk_bytes = tpk.serialize();
        let pk_hash = {
            use sha2::{Digest, Sha256};
            let sha = Sha256::digest(&pk_bytes);
            let _ = sha;
            // match zcash hash160
            let mut w = sha2::Sha256::new();
            use sha2::Digest as _;
            w.update(&pk_bytes);
            let sha = w.finalize();
            let mut r = ripemd::Ripemd160::new();
            use ripemd::Digest as _;
            r.update(sha);
            r.finalize()
        };
        let funding_addr = p2pkh_address(&tpk);
        let funding_h160 = p2pkh_h160(&tpk);
        let change_to = req
            .change_address
            .clone()
            .unwrap_or_else(|| hex::encode(funding_h160));

        let mut zsa = ZsaBuilder::new(isk.clone());
        zsa.add_issue_output(
            desc_hash,
            oaddr,
            NoteValue::from_raw(req.amount_raw),
            true,
            rng(),
        )
        .map_err(|e| HistoryError::Other(format!("add_issue_output: {e:?}")))?;
        if req.finalize {
            zsa.finalize_asset(&desc_hash)
                .map_err(|e| HistoryError::Other(format!("finalize: {e:?}")))?;
        }

        // Force a dummy Orchard bundle so ZIP-227 has a first nullifier (rho).
        let config = BuildConfig::Standard {
            sapling_anchor: None,
            orchard_anchor: Some(orchard::Anchor::empty_tree()),
            ironwood_anchor: None,
            orchard_padding: zcash_primitives::transaction::builder::BundlePadding {
                bundle_required: true,
                pad_to_minimum: None,
            },
            ironwood_padding: zcash_primitives::transaction::builder::BundlePadding::DEFAULT,
        };
        let mut builder = Builder::new(
            network,
            BlockHeight::from_u32(req.target_height.max(2)),
            config,
        );
        builder.set_zsa_builder(zsa);
        builder
            .add_transparent_p2pkh_input(
                tpk,
                OutPoint::new(utxo.txid, utxo.vout),
                TxOut::new(
                    Zatoshis::from_u64(utxo.value).map_err(|e| HistoryError::Other(e.to_string()))?,
                    utxo.script,
                ),
            )
            .map_err(|e| HistoryError::Other(format!("add input: {e}")))?;
        let fee = builder
            .get_fee(&FeeRule::standard())
            .map_err(|e| HistoryError::Other(format!("fee: {e:?}")))?;
        let fee_raw: u64 = fee.into();
        let change_zat = utxo
            .value
            .checked_sub(fee_raw)
            .ok_or_else(|| HistoryError::Other("UTXO smaller than fee".into()))?;
        if change_zat > 0 {
            let change_addr = parse_taddr(&change_to)?;
            builder
                .add_transparent_output(
                    &change_addr,
                    Zatoshis::from_u64(change_zat)
                        .map_err(|e| HistoryError::Other(e.to_string()))?,
                )
                .map_err(|e| HistoryError::Other(format!("add change: {e}")))?;
        }

        // ── PCZT pipeline (the only path that serializes IssueBundle) ──
        use pczt::roles::{
            creator::Creator, io_finalizer::IoFinalizer, issuer::Issuer as PcztIssuer,
            prover::Prover, signer::Signer as PcztSigner, spend_finalizer::SpendFinalizer,
            tx_extractor::TransactionExtractor,
        };

        let mut zsa2 = ZsaBuilder::new(isk.clone());
        zsa2.add_issue_output(
            desc_hash,
            oaddr,
            NoteValue::from_raw(req.amount_raw),
            true,
            rng(),
        )
        .map_err(|e| HistoryError::Other(format!("add_issue_output: {e:?}")))?;
        if req.finalize {
            zsa2.finalize_asset(&desc_hash)
                .map_err(|e| HistoryError::Other(format!("finalize: {e:?}")))?;
        }

        let built = builder
            .build_for_pczt(rng(), &FeeRule::standard())
            .map_err(|e| HistoryError::Other(format!("build_for_pczt: {e:?}")))?;
        let pczt = Creator::build_from_parts(built.pczt_parts)
            .map_err(|e| HistoryError::Other(format!("Creator: {e:?}")))?;

        let pczt = PcztIssuer::new(pczt)
            .build_awaiting_sighash(zsa2, rng())
            .map_err(|e| HistoryError::Other(format!("Issuer phase1: {e:?}")))?;

        let (pczt, shielded_sighash) = IoFinalizer::new(pczt)
            .finalize_io_zsa(rng())
            .map_err(|e| HistoryError::Other(format!("finalize_io_zsa: {e:?}")))?;

        let pczt = PcztIssuer::new(pczt)
            .sign(&isk, shielded_sighash)
            .map_err(|e| HistoryError::Other(format!("Issuer sign: {e:?}")))?;

        // Transparent input signature only (no real shielded spends).
        let mut signer = PcztSigner::new(pczt)
            .map_err(|e| HistoryError::Other(format!("Signer: {e:?}")))?;
        signer
            .sign_transparent(0, &tsk)
            .map_err(|e| HistoryError::Other(format!("sign_transparent: {e:?}")))?;
        let pczt = signer.finish();

        // Prove dummy Orchard actions (ZIP-227 rho host).
        let orchard_pk = orchard::circuit::ProvingKey::build_zsa();
        let pczt = Prover::new(pczt)
            .map_err(|e| HistoryError::Other(format!("Prover: {e:?}")))?
            .create_orchard_proof(rng(), &orchard_pk)
            .map_err(|e| HistoryError::Other(format!("create_orchard_proof: {e:?}")))?
            .finish();

        let pczt = SpendFinalizer::new(pczt)
            .finalize_spends()
            .map_err(|e| HistoryError::Other(format!("finalize_spends: {e:?}")))?;

        let tx = TransactionExtractor::new(pczt)
            .extract(rng())
            .map_err(|e| HistoryError::Other(format!("extract: {e:?}")))?;

        let mut tx_bytes = Vec::new();
        tx.write(&mut tx_bytes)
            .map_err(|e| HistoryError::Other(format!("serialize: {e}")))?;
        let txid = hex::encode(tx.txid().as_ref());

        Ok(IssueResult {
            asset_desc_hash: hex::encode(desc_hash),
            asset_id: hex::encode({
                let mut v = vec![0u8];
                v.extend_from_slice(&ik_bytes);
                v.extend_from_slice(&desc_hash);
                v
            }),
            asset_base: hex::encode(asset_base.to_bytes()),
            ik: hex::encode(ik_bytes),
            amount_raw: req.amount_raw,
            orchard_address: hex::encode(oaddr.to_raw_address_bytes()),
            funding_address: funding_addr,
            txid: if req.dry_run { None } else { Some(txid) },
            tx_hex: hex::encode(&tx_bytes),
            dry_run: req.dry_run,
        })
    }

    /// Parse `WIF|txid_hex:vout:value_zat:script_hex`.
    fn parse_funding(s: &str) -> Result<(SecretKey, FundingUtxo)> {
        let (wif, meta) = s
            .split_once('|')
            .ok_or_else(|| HistoryError::Other(
                "funding must be WIF|txid_hex:vout:value_zat:script_hex".into(),
            ))?;
        let tsk = decode_wif(wif.trim())?;
        let mut parts = meta.split(':');
        let txid: [u8; 32] = hex::decode(parts.next().unwrap_or_default())
            .map_err(|e| HistoryError::Other(format!("utxo txid: {e}")))?
            .try_into()
            .map_err(|_| HistoryError::Other("txid must be 32 bytes".into()))?;
        let vout: u32 = parts
            .next()
            .unwrap_or("0")
            .parse()
            .map_err(|e| HistoryError::Other(format!("utxo vout: {e}")))?;
        let value: u64 = parts
            .next()
            .unwrap_or("0")
            .parse()
            .map_err(|e| HistoryError::Other(format!("utxo value: {e}")))?;
        let script_bytes = hex::decode(parts.next().unwrap_or_default())
            .map_err(|e| HistoryError::Other(format!("utxo script: {e}")))?;
        // Prefer reconstructing the script from the P2PKH hash so the
        // zcash_script Code type is the one zcash_transparent expects.
        let script = if script_bytes.len() == 25
            && script_bytes[0] == 0x76
            && script_bytes[1] == 0xa9
            && script_bytes[2] == 0x14
        {
            let mut h = [0u8; 20];
            h.copy_from_slice(&script_bytes[3..23]);
            TransparentAddress::PublicKeyHash(h).script().into()
        } else {
            Script(zcash_script::script::Code(script_bytes))
        };
        Ok((
            tsk,
            FundingUtxo {
                txid,
                vout,
                value,
                script,
            },
        ))
    }

    struct FundingUtxo {
        txid: [u8; 32],
        vout: u32,
        value: u64,
        script: Script,
    }

    pub fn decode_wif(wif: &str) -> Result<SecretKey> {
        let raw = b58check_decode(wif)
            .ok_or_else(|| HistoryError::Other("invalid WIF checksum/encoding".into()))?;
        // testnet WIF: 0xef + 32-byte key [+ 0x01 compressed]
        if raw.len() != 33 && raw.len() != 34 {
            return Err(HistoryError::Other(format!(
                "unexpected WIF payload length {}",
                raw.len()
            )));
        }
        if raw[0] != 0xef && raw[0] != 0x80 {
            return Err(HistoryError::Other(format!(
                "unexpected WIF version {:#x}",
                raw[0]
            )));
        }
        let key = &raw[1..33];
        let mut arr = [0u8; 32];
        arr.copy_from_slice(key);
        SecretKey::from_secret_bytes(arr).map_err(|e| HistoryError::Other(format!("WIF key: {e}")))
    }

    fn parse_taddr(s: &str) -> Result<TransparentAddress> {
        // Accept hex of the 20-byte hash160, or a tm... address we decode.
        if let Ok(bytes) = hex::decode(s.trim_start_matches("0x")) {
            if bytes.len() == 20 {
                let mut h = [0u8; 20];
                h.copy_from_slice(&bytes);
                return Ok(TransparentAddress::PublicKeyHash(h));
            }
        }
        // Base58Check decode of Zcash testnet P2PKH.
        let raw = b58check_decode(s)
            .ok_or_else(|| HistoryError::Other(format!("bad t-addr {s}")))?;
        if raw.len() == 26 && raw[0] == 0x1d && raw[1] == 0x25 {
            let mut h = [0u8; 20];
            h.copy_from_slice(&raw[2..22]);
            return Ok(TransparentAddress::PublicKeyHash(h));
        }
        Err(HistoryError::Other(format!(
            "unsupported address encoding for {s}; pass hash160 hex"
        )))
    }

    fn p2pkh_h160(pk: &PublicKey) -> [u8; 20] {
        use sha2::{Digest, Sha256};
        let sha = Sha256::digest(pk.serialize());
        use ripemd::Digest as _;
        let h = ripemd::Ripemd160::digest(sha);
        let mut out = [0u8; 20];
        out.copy_from_slice(&h);
        out
    }

    pub fn p2pkh_address(pk: &PublicKey) -> String {
        let sha = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(pk.serialize());
            h.finalize()
        };
        let h160 = {
            use ripemd::Digest as _;
            use sha2::Digest as _;
            ripemd::Ripemd160::digest(sha).to_vec()
        };
        let mut payload = vec![0x1du8, 0x25];
        payload.extend_from_slice(&h160);
        let checksum = {
            use sha2::{Digest, Sha256};
            let mut a = Sha256::new();
            a.update(&payload);
            let mut b = Sha256::new();
            b.update(a.finalize());
            b.finalize()[..4].to_vec()
        };
        payload.extend_from_slice(&checksum);
        b58encode(&payload)
    }

    fn b58encode(data: &[u8]) -> String {
        const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let mut digits = vec![0u32];
        for &byte in data {
            let mut carry = byte as u32;
            for d in digits.iter_mut() {
                let val = *d * 256 + carry;
                *d = val % 58;
                carry = val / 58;
            }
            while carry > 0 {
                digits.push(carry % 58);
                carry /= 58;
            }
        }
        let mut out = String::new();
        for _ in data.iter().take_while(|b| **b == 0) {
            out.push('1');
        }
        for d in digits.iter().rev() {
            out.push(ALPHABET[*d as usize] as char);
        }
        out
    }

    fn b58check_decode(s: &str) -> Option<Vec<u8>> {
        const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
        let mut n = vec![0u32];
        for ch in s.bytes() {
            let d = ALPHABET.iter().position(|c| *c == ch)? as u32;
            let mut carry = d;
            for x in n.iter_mut() {
                let v = *x * 58 + carry;
                *x = v & 0xff;
                carry = v >> 8;
            }
            while carry > 0 {
                n.push(carry & 0xff);
                carry >>= 8;
            }
        }
        let pad = s.bytes().take_while(|c| *c == b'1').count();
        let mut bytes = vec![0u8; pad];
        bytes.extend(n.iter().rev().map(|b| *b as u8));
        if bytes.len() < 5 {
            return None;
        }
        let (payload, checksum) = bytes.split_at(bytes.len() - 4);
        let mut a = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(payload);
            h.finalize()
        };
        let mut b = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(a);
            h.finalize()
        };
        if b[..4] != *checksum {
            return None;
        }
        Some(payload.to_vec())
    }
}

#[cfg(feature = "issuer")]
pub use imp::{decode_wif, derive_orchard_fvk, issue_asset, orchard_address, rng, IssueRequest, IssueResult};

/// Build (and optionally broadcast) an issuance.
#[cfg(feature = "issuer")]
pub async fn issue_and_broadcast(
    mut req: IssueRequest,
    mut client: Option<&mut LwdClient>,
) -> Result<IssueResult> {
    if let Some(c) = client.as_deref_mut() {
        let (tip, _) = c.latest_block().await?;
        if req.target_height == 0 {
            req.target_height = tip;
        }
    }
    let out = issue_asset(&req)?;
    if !req.dry_run {
        let client = client
            .as_deref_mut()
            .ok_or_else(|| HistoryError::Network("broadcast needs --lwd-url".into()))?;
        let raw = hex::decode(&out.tx_hex)
            .map_err(|e| HistoryError::Other(format!("tx hex: {e}")))?;
        let msg = client.send_transaction(&raw).await?;
        let mut out = out;
        out.txid = Some(msg);
        return Ok(out);
    }
    Ok(out)
}

#[cfg(not(feature = "issuer"))]
pub async fn issue_and_broadcast(
    _req: serde_json::Value,
    _client: Option<&mut LwdClient>,
) -> Result<serde_json::Value> {
    Err(HistoryError::Other(
        "built without `issuer` feature".into(),
    ))
}
