# Dependencies and pins

## This crate (`zsa-history`)

| Crate | Version | Purpose | License (upstream) |
|---|---|---|---|
| clap | 4.5 | CLI | MIT/Apache-2.0 |
| serde / serde_json | 1 | JSON output | MIT/Apache-2.0 |
| rusqlite | 0.32 (bundled) | Read-only wallet SQLite | MIT |
| tonic | 0.12 | Lightwalletd gRPC (TLS, webpki roots) | MIT |
| prost | 0.13 | Protobuf | Apache-2.0 |
| tokio | 1 | Async runtime | MIT |
| thiserror / anyhow | 2 / 1 | Errors | MIT/Apache-2.0 |
| hex / base64 | 0.4 / 0.22 | Encodings | MIT/Apache-2.0 |
| tonic-build | 0.12 | `protoc` codegen | MIT |

No Orchard/librustzcash dependency is required for balance reconstruction.
That keeps the pure `history` module WASM-friendly for later browser work.

## Zkool reference pins

From `upstream Zkool/rust/Cargo.toml` `[patch.crates-io]` + `Cargo.lock`:

| Package | Source | Rev |
|---|---|---|
| orchard 0.17.0 | zcash-shielded-assets/orchard | `be62b6ecae2a239bdb18be88e76143ff79e9d79e` |
| sapling-crypto 0.10.0 | zcash-shielded-assets/sapling-crypto | `887244d1328b36704629fff1d7f7e4a0d75cad91` |
| zcash_* / pczt | zcash-shielded-assets/librustzcash | `179557d4d93f3c263db2308b8ef5d248e37a30f7` |
| zcash_voting | hhanh00/zcash_voting | `575bcac03d296d66fe0f51e3c89bbe2a04f2c208` |
| zcash-trees | hhanh00/zcash-trees | `2d12c44b49eccf74837aaf6517d762e2c8058f22` |

Official `zcash/orchard` / `zcash/librustzcash` crates.io releases are **not**
drop-in compatible with this ZSA testnet (ZSA note versions, `OrchardMode::Zsa`,
branch id `0x77190ad8`).

## Protos

`protos/compact_formats.proto` and `protos/service.proto` are copied from
Zkool (`8fd47e24`) and extend the standard lightwalletd CompactTx with:

- `repeated CompactOrchardAction ironwoodActions = 9`
- `repeated bytes issuances = 10` (serialized `CompactIssuance`)

## Wallet compatibility

| Wallet DB | Supported |
|---|---|
| Zkool plaintext SQLite | Yes (read-only) |
| Zkool SQLCipher | No — explicit error |
| Custom schemas | No — must match Zkool tables/columns above |

## Protocol specs consulted

- https://zips.z.cash/zip-0226 (issuance)
- https://zips.z.cash/zip-0227 (asset identifiers / note structure)
- https://zips.z.cash/zip-0228 (transfer / burn)
- Compact issuance comments in Zkool `protos/compact_formats.proto`
