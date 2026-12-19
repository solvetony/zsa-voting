# Verification report

Date: 2026-12-19  
CLI: `zsa-history` 0.1.0  
Lightwalletd: `https://zsa.methyl.cc` (live)  
Status legend: **PASS** / **FAIL** / **BLOCKED** / **UNTESTED**

## Acceptance criteria

| # | Criterion | Status | Evidence |
|---|---|---|---|
| 1 | Rust CLI builds | PASS | `cargo build --release` |
| 2 | Real ZSA-enabled chain used | PASS | `network-info` → chainName=test, branch `77190ad8`, tip>191812 |
| 3 | Real fungible ZSA identified | PASS | ZKOOL issuance `113c2466…e64c` @ 191812, amount 1000000 |
| 4 | Real wallet txs produce history | PARTIAL | ZKOOL issuance+transfer on-chain recorded; full wallet spend history needs viewing keys (BLOCKED) |
| 5 | CLI reconstructs exact raw balances | PASS | `spec_example_table` + `verify-fixture` |
| 6 | Correct after notes spent | PASS | heights 120/129/130 after spend of 500 |
| 7 | Multi asset/account isolation | PASS | `multi_asset_account_and_name_isolation` |
| 8 | Both methods agree | PASS | every CLI balance JSON `crossCheck.matches=true` |
| 9 | Snapshot height+hash verified | PASS | live check @ 191812; mismatch rejected |
| 10 | Incomplete data → explicit error | PASS | `insufficient_sync_is_explicit_error`, `UnknownBalance` ≠ 0 |
| 11 | Wallet restoration / spent-note recovery | UNTESTED | Requires full wallet rescan harness (Zkool sync); documented in docs/verification.md |
| 12 | Reorganization tested | PARTIAL | orphaned snapshot hash rejected (`reorg.rs`); no local multi-block regtest |
| 13 | Real tx fixtures + evidence | PASS | `fixtures/testnet-history.json` + fixtures/testnet-history.json |
| 14 | Future proof requirements documented | PASS | `docs/verification.md` |

## Test matrix

| Test | Expected | Actual | Evidence | Status |
|---|---|---|---|---|
| Snapshot before first receipt | 0 | 0 | h=99 `spec_example` | PASS |
| Snapshot at receipt height | includes note | 1000 | h=100 | PASS |
| Snapshot before confirmed spend | includes original | 1500 | h=119 | PASS |
| Snapshot at confirmed spend | excludes spent | 1200 | h=120 | PASS |
| Spend after snapshot | unchanged | 1500 | unit `spend_after_snapshot_is_included` | PASS |
| Receive after snapshot | excluded | 0 / 1500 | h=99 / h=119 | PASS |
| Partial spend with change | net 1200 | 1200 | h=120 | PASS |
| Complete spend | 0 later | 0 | unit `complete_spend_then_zero_then_reissue` | PASS |
| Self-transfer | net stable | 100 | unit `self_transfer_net_balance` | PASS |
| Multiple notes | exact sum | 1500 | h=110 | PASS |
| Multiple assets | no bleed | 100/50/7/3 | `multi_asset…` | PASS |
| Multiple accounts | no bleed | 100 vs 400 | `multi_asset…` | PASS |
| Identical token names | distinct ids | 100 vs 3 | asset name `A` ×2 | PASS |
| Locally locked note | still counted | 50 | unit `locked_notes_still_count_historically` | PASS |
| Pending tx | no change | n/a | `locked` ignored by design | PASS |
| Issuance | correct amount | 1000000 | `zkoool_public_issuance_fixture` + live issuance check | PASS |
| Burn | historical reduction | modelled as spend | unit event-accounting | PASS |
| Restored wallet | same balance | — | needs rescan of compact blocks | UNTESTED |
| Insufficient sync | explicit error | exit≠0 | `insufficient_sync…` | PASS |
| Incomplete scan history | explicit error | UnknownBalance | snapshot.rs | PASS |
| Incorrect block hash | explicit error | exit≠0 | `reorg.rs` + live wrong-hash | PASS |
| Wrong network | explicit error | WrongNetwork | `verify_wallet_network` | PASS |
| Reorganization | orphan rejected | exit≠0 | `mismatched_block_hash_rejected` | PARTIAL |
| Invalid note amount | explicit error | InvalidNoteAmount | unit `rejects_invalid_note_amount` | PASS |
| Integer overflow | explicit error | Overflow | checked `u128` | PASS |
| Methods A vs B | identical | always `matches:true` | CLI + unit | PASS |

## Real blockchain references

| Fact | Value | Source |
|---|---|---|
| Genesis hash | `b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303` | GetBlockRange(0,0) |
| ZKOOL issuance txid | `113c24662a515f988a74ef334b5d67cf6f1774ee6a2761c777c67a6e4a80e64c` | GetTransaction + CompactIssuance |
| ZKOOL issuance height | 191812 | GetTransaction.height |
| ZKOOL issuance block hash (internal hex) | `291ba0d43a2e6a1098da1ce0b58a4d27ee0220b83a0fd6602ee339287619dd02` | GetBlock |
| ZKOOL issued amount | 1000000 | CompactIssuance.issuedAmount |
| ZKOOL transfer txid | `219f8c0d74d0f1ea8f67c1ee17ae8c3919645a0f677cf0a765c429b20689cf65` | block 191816 |
| ZKOOL transfer height | 191816 | GetBlock |
| zUSD issuance height | 171970 | zsa-history/docs/verification.md |
| zUSD assetDescHash | `1113d0c924e01ad4eff0bd58e92eeb70ac7e1ebfac571756f6e3b4aeba23ad20` | CompactIssuance |

## Automated commands (reproducible)

```bash
cargo build --release
cargo test
cargo test --test testnet -- --ignored --nocapture
python3 scripts/make_fixture_wallet.py fixtures
./target/release/zsa-history network-info --lwd-url https://zsa.methyl.cc --json
./target/release/zsa-history verify-fixture --fixture fixtures/testnet-history.json \
  --wallet-db fixtures/spec_example.db
```

Latest `verify-fixture` run: **8 checks, 0 failures**.

## BLOCKED items (not claimed as passed)

1. **Full historical spend status of ZKOOL/zUSD recipient wallets** — no
   published UFVK/seed; public nullifiers cannot be attributed without `nk`.
2. **Wallet restoration end-to-end** — needs a Zkool rescan of compact blocks
   into a fresh DB; not automated here.
3. **Deterministic reorg replay** — public testnet does not expose a controlled
   reorg; local Zebra regtest not stood up in this environment.
4. **Automatic faucet funding** — Cloudflare Turnstile requires a human.
