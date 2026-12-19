//! Canonical ZSA asset identifiers (ZIP-227).

use crate::error::{HistoryError, Result};
use crate::history::AssetId;

/// Asset metadata discovered from a wallet database or compact issuance.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetMeta {
    pub asset_base: AssetId,
    /// BLAKE2b-256 asset description hash (ZIP-227).
    pub asset_desc_hash: Option<String>,
    /// Issuer validating key (algorithm byte + x-only pubkey), hex.
    pub ik: Option<String>,
    pub asset_name: Option<String>,
    pub finalized: bool,
    pub first_seen_height: Option<u32>,
    /// Whether this row was discovered by the selected wallet (vs a global registry).
    pub discovered_by_wallet: bool,
}

/// Derive asset_id bytes: `0x00 || ik || asset_desc_hash` (ZIP-227 V0).
pub fn asset_id_v0(ik: &[u8], asset_desc_hash: &[u8]) -> Result<Vec<u8>> {
    if asset_desc_hash.len() != 32 {
        return Err(HistoryError::UnsupportedAsset(format!(
            "asset_desc_hash must be 32 bytes, got {}",
            asset_desc_hash.len()
        )));
    }
    // ik is 33 bytes: algorithm byte 0x00 + 32-byte x-only pubkey.
    if ik.len() != 33 {
        return Err(HistoryError::UnsupportedAsset(format!(
            "ik must be 33 bytes, got {}",
            ik.len()
        )));
    }
    let mut out = Vec::with_capacity(1 + 33 + 32);
    out.push(0u8);
    out.extend_from_slice(ik);
    out.extend_from_slice(asset_desc_hash);
    Ok(out)
}

/// Parse a 32-byte asset_base hex string into an [`AssetId`].
pub fn parse_asset_base_hex(s: &str) -> Result<AssetId> {
    let s = s.trim();
    let bytes = hex::decode(s.strip_prefix("0x").unwrap_or(s))
        .map_err(|e| HistoryError::UnsupportedAsset(format!("invalid asset_base hex: {e}")))?;
    if bytes.len() != 32 {
        return Err(HistoryError::UnsupportedAsset(format!(
            "asset_base must be 32 bytes, got {}",
            bytes.len()
        )));
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Ok(AssetId(arr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zec_sentinel_is_zero() {
        assert!(AssetId::zec().is_zec());
        assert_eq!(AssetId::zec().to_hex(), "00".repeat(32));
    }

    #[test]
    fn parse_roundtrip() {
        let hex = "ca86a9fde68321f06d792600bdcf8cc923719db1d052323e01e1a3a99779cab1";
        let id = parse_asset_base_hex(hex).unwrap();
        assert_eq!(id.to_hex(), hex);
    }

    #[test]
    fn asset_id_v0_layout() {
        let ik = vec![0u8; 33];
        let desc = vec![7u8; 32];
        let id = asset_id_v0(&ik, &desc).unwrap();
        assert_eq!(id.len(), 66);
        assert_eq!(id[0], 0);
        assert_eq!(&id[1..34], &ik[..]);
        assert_eq!(&id[34..], &desc[..]);
    }

    #[test]
    fn rejects_bad_lengths() {
        assert!(parse_asset_base_hex("abcd").is_err());
        assert!(asset_id_v0(&[0u8; 32], &[0u8; 32]).is_err());
        assert!(asset_id_v0(&[0u8; 33], &[0u8; 31]).is_err());
    }
}
