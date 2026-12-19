# zsa-history

Historical **Zcash Shielded Asset (ZSA)** balance reconstruction CLI.

Given a Zkool-compatible wallet database, a wallet account, a canonical asset
identifier, and an end-of-block snapshot height, `zsa-history` reconstructs
the raw balance of notes that existed and remained unspent at that height.

This is the first milestone for a future ZSA token-weighted governance
application. It does **not** implement voting, browser wallets, Zconnect, or
zero-knowledge proof circuits.

> **Trust model.** This tool reconstructs balances from local wallet note and
> spend records (and, for the ZSA testnet, public compact-issuance openings).
> A successful calculation is **not** a zero-knowledge proof and **not** a
> trustless balance verifier.

## Build

Requirements:

- Rust 1.75+ (tested with 1.100.1)
- `protoc` (Protocol Buffers compiler) on `PATH` for the lightwalletd client
- Network access to `https://zsa.methyl.cc` for online snapshot verification

```bash
cargo build --release
./target/release/zsa-history --help
```

Run tests (offline):

```bash
cargo test
```

Run live testnet tests:

```bash
cargo test --test testnet -- --ignored --nocapture
```

## Commands

### Network inspection

```bash
zsa-history network-info --lwd-url https://zsa.methyl.cc
```

Returns verified network identity, genesis hash, chain height, and consensus
branch id.

### Asset discovery (wallet-local)

```bash
zsa-history assets --wallet-db ./wallet.db --account 1 --json
```

Lists canonical asset identifiers discovered by the selected wallet. This is
**not** a global asset registry.

### Historical balance

```bash
zsa-history balance \
  --wallet-db ./wallet.db \
  --account 1 \
  --asset-id "$ASSET_ID" \
  --height 110 \
  --block-hash "$BLOCK_HASH" \
  --lwd-url https://zsa.methyl.cc \
  --json
```

Output includes:

- `balanceRaw` — Method A (historical note selection)
- `eligibleNoteCount`
- `crossCheck` — Method B (historical event accounting) and whether they match
- `snapshotVerified` — block hash / genesis checked against the canonical chain

Use `--offline` to skip live chain calls (wallet-stored headers required).

### Historical balance range

```bash
zsa-history history \
  --wallet-db ./wallet.db \
  --account 1 \
  --asset-id "$ASSET_ID" \
  --from-height 90 \
  --to-height 140 \
  --json
```

Returns balances at event heights (creation/spend) and range endpoints only.

### Fixture verification

```bash
zsa-history verify-fixture --fixture ./fixtures/testnet-history.json
```

Nonzero exit status on any failed check.

## Historical balance semantics

A note is eligible at end-of-block height `H` when:

1. It belongs to the requested wallet account.
2. Its canonical asset identifier matches the requested asset.
3. Its creation height is `<= H`.
4. It has not been spent, or its confirmed spend height is `> H`.
5. Creation and spend rows belong to the selected canonical chain.

Notes spent **after** `H` remain included. Notes created **after** `H` are
excluded. Notes spent **in** block `H` are excluded (end-of-block snapshot).

Locally locked notes remain historically eligible. Pending transactions do not
change confirmed historical balances.

Two independent methods must agree:

| Method | Rule |
|---|---|
| A `historical-note-selection` | Sum raw values of eligible notes |
| B `historical-event-accounting` | Received-through-H minus spent-through-H |

Method B accounts for change notes and self-transfers without double-counting
outgoing payment amounts versus consumed note values.

## Example (task specification table)

Wallet receives 1000 @ 100, 500 @ 110, spends 300 net @ 120 (spend 500 +
change 200), receives 200 @ 130:

| Height | Expected raw balance |
|---:|---:|
| 99 | 0 |
| 100 | 1000 |
| 109 | 1000 |
| 110 | 1500 |
| 119 | 1500 |
| 120 | 1200 |
| 129 | 1200 |
| 130 | 1400 |

This is reproduced by `fixtures/spec_example.db` and
`tests/historical_balance.rs`.

## Fixture reproduction

```bash
python3 scripts/make_fixture_wallet.py fixtures
cargo test
cargo test --test testnet -- --ignored --nocapture
./target/release/zsa-history verify-fixture --fixture fixtures/testnet-history.json
```

Fixtures contain **no private credentials**. `zkoool_public.db` records only
public CompactTx.issuance openings observed on the ZSA testnet.

## Privacy and security

- Never transmits spending keys or viewing keys.
- Opens wallet databases **read-only**.
- Does not print private note openings in normal JSON output.
- Use dedicated disposable testnet wallets.
- Encrypted (SQLCipher) Zkool wallets are not opened by this tool.

## Known limitations

1. **Shielded balances require wallet-local note data.** Public txids and asset
   ids are insufficient. Without a synced wallet (or authorized viewing
   material) the CLI reports *unknown*, not zero.
2. **Wallet restoration of spent notes** depends on a full rescan of compact
   blocks. Spent notes are retained in the Zkool schema; a restored wallet
   must rescan from birth height.
3. **Reorg handling** is tested as snapshot-hash rejection (orphaned snapshots
   fail). Deterministic multi-block reorgs need a local regtest (not included
   here because the public testnet did not provide them).
4. **SQLCipher-encrypted wallets** are rejected with an explicit error.
5. **Asset names** are wallet-local metadata; the canonical id is the 32-byte
   `asset_base` (or `assetDescHash`/`ik` pair on this testnet’s compact
   issuance stream).

See `docs/` for verification evidence and dependency pins.
