//! Lightwalletd gRPC client (read-only) for snapshot identity and chain data.

use crate::error::{HistoryError, Result};
use crate::history::SnapshotId;
use std::time::Duration;

pub mod proto {
    tonic::include_proto!("cash.z.wallet.sdk.rpc");
}

use proto::compact_tx_streamer_client::CompactTxStreamerClient;
use proto::{BlockId, BlockRange, ChainSpec, Empty};

/// Verified network identity from a lightwalletd endpoint.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInfo {
    pub network_id: String,
    pub genesis_hash: String,
    pub chain_height: u32,
    pub sapling_activation_height: u32,
    pub consensus_branch_id: String,
    pub lightwalletd_version: String,
    pub vendor: String,
    pub zcashd_build: String,
    pub zcashd_subversion: String,
    pub lwd_url: String,
}

/// Compact issuance record as exposed by ZSA-enabled lightwalletd.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactIssuanceInfo {
    pub asset_desc_hash: String,
    pub finalize: bool,
    pub ik: String,
    pub issued_amount: u64,
    pub note_count: usize,
}

/// A compact block summary used for fixture verification.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockSummary {
    pub height: u32,
    pub hash: String,
    pub prev_hash: String,
    pub time: u32,
    pub tx_count: usize,
    pub issuances: Vec<CompactIssuanceInfo>,
    pub orchard_commitment_tree_size: Option<u64>,
}

pub struct LwdClient {
    url: String,
    inner: CompactTxStreamerClient<tonic::transport::Channel>,
}

fn hex_of(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

impl LwdClient {
    pub async fn connect(url: &str) -> Result<Self> {
        let trimmed = url.trim_end_matches('/').to_string();
        let host = trimmed
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .to_string();
        let tls = tonic::transport::ClientTlsConfig::new()
            .with_webpki_roots()
            .domain_name(&host);
        let endpoint = tonic::transport::Endpoint::from_shared(trimmed.clone())
            .map_err(|e| HistoryError::Network(format!("invalid lwd url {url}: {e}")))?
            .tls_config(tls)
            .map_err(|e| HistoryError::Network(format!("tls config: {e}")))?
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(180))
            .http2_keep_alive_interval(Duration::from_secs(30))
            .keep_alive_timeout(Duration::from_secs(10))
            .keep_alive_while_idle(true);
        let channel = endpoint
            .connect()
            .await
            .map_err(|e| HistoryError::Network(format!("connect {trimmed} (host={host}): {e}")))?;
        let inner = CompactTxStreamerClient::new(channel);
        Ok(Self {
            url: trimmed,
            inner,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub async fn lightd_info(&mut self) -> Result<NetworkInfo> {
        let info = self
            .inner
            .get_lightd_info(Empty {})
            .await
            .map_err(|e| HistoryError::Network(format!("GetLightdInfo: {e}")))?
            .into_inner();
        Ok(NetworkInfo {
            network_id: info.chain_name.clone(),
            genesis_hash: String::new(), // filled by caller via genesis lookup
            chain_height: info.block_height as u32,
            sapling_activation_height: info.sapling_activation_height as u32,
            consensus_branch_id: info.consensus_branch_id,
            lightwalletd_version: info.version,
            vendor: info.vendor,
            zcashd_build: info.zcashd_build,
            zcashd_subversion: info.zcashd_subversion,
            lwd_url: self.url.clone(),
        })
    }

    pub async fn latest_block(&mut self) -> Result<(u32, String)> {
        let b = self
            .inner
            .get_latest_block(ChainSpec {})
            .await
            .map_err(|e| HistoryError::Network(format!("GetLatestBlock: {e}")))?
            .into_inner();
        Ok((b.height as u32, hex_of(&b.hash)))
    }

    pub async fn block_hash_at(&mut self, height: u32) -> Result<String> {
        let b = self
            .inner
            .get_block(BlockId {
                height: height as u64,
                hash: vec![],
            })
            .await
            .map_err(|e| HistoryError::Network(format!("GetBlock({height}): {e}")))?
            .into_inner();
        Ok(hex_of(&b.hash))
    }

    /// Fetch a block summary including any ZSA issuances.
    pub async fn block_summary(&mut self, height: u32) -> Result<BlockSummary> {
        let b = self
            .inner
            .get_block(BlockId {
                height: height as u64,
                hash: vec![],
            })
            .await
            .map_err(|e| HistoryError::Network(format!("GetBlock({height}): {e}")))?
            .into_inner();
        let mut issuances = Vec::new();
        for tx in &b.vtx {
            for iss in &tx.issuances {
                // issuances are serialized CompactIssuance bytes; decode if prost
                // generated the type. Fall back to hex dump when undecoded.
                if let Some(info) = decode_compact_issuance(iss) {
                    issuances.push(info);
                }
            }
        }
        Ok(BlockSummary {
            height: b.height as u32,
            hash: hex_of(&b.hash),
            prev_hash: hex_of(&b.prev_hash),
            time: b.time,
            tx_count: b.vtx.len(),
            issuances,
            orchard_commitment_tree_size: None,
        })
    }

    /// Fetch the tree state (commitment tree roots) at a height.
    pub async fn tree_state(&mut self, height: u32) -> Result<(String, String)> {
        let ts = self
            .inner
            .get_tree_state(BlockId {
                height: height as u64,
                hash: vec![],
            })
            .await
            .map_err(|e| HistoryError::Network(format!("GetTreeState({height}): {e}")))?
            .into_inner();
        eprintln!("TS hash_len={} tree_field_len={} tree_head={}", ts.hash.len(), ts.orchard_tree.len(), &ts.orchard_tree[..ts.orchard_tree.len().min(24)]);
        Ok((hex::encode(&ts.hash), ts.orchard_tree))
    }

    /// Genesis hash via GetBlockRange(0,0) because GetBlock(0) is rejected
    /// (proto3 default height is indistinguishable from unset).
    pub async fn genesis_hash(&mut self) -> Result<String> {
        use futures::StreamExt;
        let mut stream = self
            .inner
            .get_block_range(BlockRange {
                start: Some(BlockId {
                    height: 0,
                    hash: vec![],
                }),
                end: Some(BlockId {
                    height: 0,
                    hash: vec![],
                }),
                spam_filter_threshold: 0,
            })
            .await
            .map_err(|e| HistoryError::Network(format!("GetBlockRange(0,0): {e}")))?
            .into_inner();
        if let Some(block) = stream.next().await {
            let b = block.map_err(|e| HistoryError::Network(format!("genesis stream: {e}")))?;
            return Ok(hex_of(&b.hash));
        }
        Err(HistoryError::Network("empty genesis range".into()))
    }

    /// Verify that `hash` is the canonical block hash at `height`.
    pub async fn verify_block_hash(&mut self, height: u32, hash: &str) -> Result<bool> {
        let actual = self.block_hash_at(height).await?;
        Ok(actual.eq_ignore_ascii_case(hash))
    }

    /// Full network inspection used by `network-info`.
    pub async fn inspect(&mut self) -> Result<NetworkInfo> {
        let mut info = self.lightd_info().await?;
        let (tip, _tip_hash) = self.latest_block().await?;
        info.chain_height = tip;
        match self.genesis_hash().await {
            Ok(g) => info.genesis_hash = g,
            Err(e) => {
                tracing::warn!("genesis lookup failed: {e}");
            }
        }
        Ok(info)
    }

    /// Collect Orchard tree leaves from compact blocks `[from, to]` in
    /// insertion order (per tx: action cmx, then issuance note openings).
    pub async fn orchard_leaves_in_range(
        &mut self,
        from: u32,
        to: u32,
    ) -> Result<Vec<LeafEvent>> {
        let mut leaves = Vec::new();
        for h in from..=to {
            let b = self
                .inner
                .get_block(BlockId {
                    height: h as u64,
                    hash: vec![],
                })
                .await
                .map_err(|e| HistoryError::Network(format!("GetBlock({h}): {e}")))?
                .into_inner();
            for tx in &b.vtx {
                for action in tx.actions.iter().chain(tx.ironwood_actions.iter()) {
                    if action.cmx.len() == 32 {
                        let mut cmx = [0u8; 32];
                        cmx.copy_from_slice(&action.cmx);
                        leaves.push(LeafEvent::Cmx { height: h, cmx });
                    }
                }
                for iss in &tx.issuances {
                    if let Some(notes) = decode_compact_issuance_notes(iss) {
                        for n in notes {
                            leaves.push(LeafEvent::IssuanceNote { height: h, note: n });
                        }
                    }
                }
            }
        }
        Ok(leaves)
    }

    /// Fetch transparent UTXOs for addresses (P2PKH).
    pub async fn address_utxos(&mut self, addresses: &[String]) -> Result<Vec<Utxo>> {
        let req = proto::GetAddressUtxosArg {
            addresses: addresses.to_vec(),
            start_height: 0,
            max_entries: 0,
        };
        match self.inner.get_address_utxos(req).await {
            Ok(resp) => {
                let mut out = Vec::new();
                for u in resp.into_inner().address_utxos {
                    out.push(Utxo {
                        txid: hex_of(&u.txid),
                        index: u.index as u32,
                        value_zat: u.value_zat as u64,
                        script: hex_of(&u.script),
                        height: u.height as u32,
                    });
                }
                Ok(out)
            }
            Err(e) => Err(HistoryError::Network(format!("GetAddressUtxos: {e}"))),
        }
    }

    /// Broadcast a raw transaction.
    pub async fn send_transaction(&mut self, raw: &[u8]) -> Result<String> {
        let resp = self
            .inner
            .send_transaction(proto::RawTransaction {
                data: raw.to_vec(),
                height: 0,
            })
            .await
            .map_err(|e| HistoryError::Network(format!("SendTransaction: {e}")))?
            .into_inner();
        if resp.error_code != 0 {
            return Err(HistoryError::Network(format!(
                "SendTransaction rejected: {} ({})",
                resp.error_message, resp.error_code
            )));
        }
        Ok(resp.error_message)
    }
}

/// Transparent UTXO.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Utxo {
    pub txid: String,
    pub index: u32,
    pub value_zat: u64,
    pub script: String,
    pub height: u32,
}

/// Decode CompactIssuance note commitments (computed externally and passed
/// via a side channel in the CLI; this parses notes and returns raw openings
/// so the caller can compute cmx with orchard::Note).
#[derive(Debug, Clone)]
pub enum LeafEvent {
    Cmx { height: u32, cmx: [u8; 32] },
    IssuanceNote { height: u32, note: IssuanceNoteOpening },
}

#[derive(Debug, Clone)]
pub struct IssuanceNoteOpening {
    pub recipient: Vec<u8>,
    pub value: u64,
    pub rho: Vec<u8>,
    pub rseed: Vec<u8>,
}

fn decode_compact_issuance_notes(bytes: &[u8]) -> Option<Vec<IssuanceNoteOpening>> {
    let mut notes = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let (key, n1) = decode_varint(bytes, i)?;
        i += n1;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u32;
        if field == 5 && wire == 2 {
            let (len, n2) = decode_varint(bytes, i)?;
            i += n2;
            let end = i + len as usize;
            if end > bytes.len() {
                return None;
            }
            if let Some(n) = decode_issue_note(&bytes[i..end]) {
                notes.push(n);
            }
            i = end;
        } else {
            match wire {
                0 => {
                    let (_, n2) = decode_varint(bytes, i)?;
                    i += n2;
                }
                2 => {
                    let (len, n2) = decode_varint(bytes, i)?;
                    i += n2 + len as usize;
                }
                _ => return None,
            }
        }
    }
    Some(notes)
}

fn decode_issue_note(bytes: &[u8]) -> Option<IssuanceNoteOpening> {
    let mut n = IssuanceNoteOpening {
        recipient: vec![],
        value: 0,
        rho: vec![],
        rseed: vec![],
    };
    let mut i = 0usize;
    while i < bytes.len() {
        let (key, n1) = decode_varint(bytes, i)?;
        i += n1;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u32;
        match (field, wire) {
            (1, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                n.recipient = bytes[i..i + len as usize].to_vec();
                i += len as usize;
            }
            (2, 0) => {
                let (v, n2) = decode_varint(bytes, i)?;
                i += n2;
                n.value = v;
            }
            (3, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                n.rho = bytes[i..i + len as usize].to_vec();
                i += len as usize;
            }
            (4, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                n.rseed = bytes[i..i + len as usize].to_vec();
                i += len as usize;
            }
            (_, 0) => {
                let (_, n2) = decode_varint(bytes, i)?;
                i += n2;
            }
            (_, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2 + len as usize;
            }
            _ => return None,
        }
    }
    Some(n)
}

/// Decode a CompactIssuance protobuf blob (field tags from compact_formats.proto).
fn decode_compact_issuance(bytes: &[u8]) -> Option<CompactIssuanceInfo> {
    // Hand-rolled minimal protobuf decode for CompactIssuance:
    // 1 assetDescHash bytes, 2 finalize bool, 3 ik bytes, 4 issuedAmount uint64,
    // 5 repeated CompactIssueNote.
    let mut asset_desc_hash = String::new();
    let mut finalize = false;
    let mut ik = String::new();
    let mut issued_amount = 0u64;
    let mut note_count = 0usize;

    let mut i = 0usize;
    while i < bytes.len() {
        let (key, n1) = decode_varint(bytes, i)?;
        i += n1;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u32;
        match (field, wire) {
            (1, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                let end = i + len as usize;
                if end > bytes.len() {
                    return None;
                }
                asset_desc_hash = hex::encode(&bytes[i..end]);
                i = end;
            }
            (2, 0) => {
                let (v, n2) = decode_varint(bytes, i)?;
                i += n2;
                finalize = v != 0;
            }
            (3, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                let end = i + len as usize;
                if end > bytes.len() {
                    return None;
                }
                ik = hex::encode(&bytes[i..end]);
                i = end;
            }
            (4, 0) => {
                let (v, n2) = decode_varint(bytes, i)?;
                i += n2;
                issued_amount = v;
            }
            (5, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2;
                let end = i + len as usize;
                if end > bytes.len() {
                    return None;
                }
                note_count += 1;
                i = end;
            }
            (_, 0) => {
                let (_, n2) = decode_varint(bytes, i)?;
                i += n2;
            }
            (_, 2) => {
                let (len, n2) = decode_varint(bytes, i)?;
                i += n2 + len as usize;
            }
            _ => return None,
        }
    }
    Some(CompactIssuanceInfo {
        asset_desc_hash,
        finalize,
        ik,
        issued_amount,
        note_count,
    })
}

fn decode_varint(buf: &[u8], mut i: usize) -> Option<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0;
    let start = i;
    while i < buf.len() {
        let b = buf[i];
        i += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Some((result, i - start));
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
    None
}

/// Build a snapshot id from network info + height + block hash.
pub fn snapshot_id(info: &NetworkInfo, height: u32, block_hash: &str) -> SnapshotId {
    SnapshotId {
        network_id: info.network_id.clone(),
        genesis_hash: info.genesis_hash.clone(),
        height,
        block_hash: block_hash.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_compact_issuance() {
        // hand-encode: field1 desc 32x0xAB, field2 finalize=1, field4 amount=1000000
        let mut buf = Vec::new();
        // field 1, wire 2
        buf.push(0x0a);
        buf.push(32);
        buf.extend(std::iter::repeat(0xABu8).take(32));
        // field 2, wire 0, value 1
        buf.push(0x10);
        buf.push(1);
        // field 4, wire 0, value 1000000 = 0x0F4240 -> varint 0xC0 C8 F0 04?
        // 1000000 = 0xF4240. varint: 0xC0 0xC8 0xF0 0x04
        buf.push(0x20);
        buf.extend([0xC0, 0x84, 0x3D]); // varint(1_000_000)
        let info = decode_compact_issuance(&buf).unwrap();
        assert_eq!(info.asset_desc_hash.len(), 64);
        assert!(info.finalize);
        assert_eq!(info.issued_amount, 1_000_000);
    }
}
