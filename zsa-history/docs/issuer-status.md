# Minimal ZSA issuer — complete (2026-12-19)

## Result: HIST minted on public ZSA testnet

| Field | Value |
|---|---|
| Asset name | **HIST** |
| Amount | **1,000,000** raw (finalized) |
| Height | **279488** |
| Txid (display) | `ea3ad6489b4cd81aa36fa51d6add90fcd963317e7f453637cb106e7f9d27e06c` |
| Block hash (b64) | `fIiSYDwMtvnHm31LC86+DfdrYFG1lqQjQHWHk51BWQI=` |
| assetBase | `51fc883987556b4f824e56ec2d28b7ac07ab11519cf8fce96e1fe3ff276e408a` |
| assetDescHash | `4adaae45a7bf6cb23f65fb7dd2628ad9aedd0c5d7486e77455851df85c8c4c01` |
| ik | `0062d361d81b08744b807e82eb7417ad3c0585cfda986e1cff5c3dac54347401c5` |
| Tx size | 9,928 bytes (2 Orchard actions + issuance bundle) |

## PCZT pipeline (required)

`Builder::build()` does **not** serialize `IssueBundle` at the pinned ZSA
revision. The supported path is:

1. `Builder::set_zsa_builder` + `build_for_pczt`
2. `Creator::build_from_parts`
3. `Issuer::build_awaiting_sighash` (ZIP-227 rho from first Orchard nullifier)
4. `IoFinalizer::finalize_io_zsa` → shielded sighash
5. `Issuer::sign`
6. `Signer::sign_transparent`
7. `Prover::create_orchard_proof` (dummy Orchard actions, `ProvingKey::build_zsa`)
8. `SpendFinalizer::finalize_spends`
9. `TransactionExtractor::extract` → `SendTransaction`

Dummy Orchard actions (`BundlePadding { bundle_required: true }`) supply the
first nullifier required for issuance-note rho.

## Funding history

1. Faucet 0.01 tZEC @ 279455 to `tmQzgsihh9cDNMukWkcVHJHADvig1nEqzd9`
2. Transparent spend (early build) @ 279482 — fee 15k, change 985k
3. **HIST issuance** @ 279488 funded from the 985k change UTXO

## Historical balance (CLI)

```
zsa-history balance --wallet-db fixtures/hist_public.db --account 1 \
  --asset-id 51fc883987556b4f824e56ec2d28b7ac07ab11519cf8fce96e1fe3ff276e408a \
  --height 279488 --block-hash fIiSYDwMtvnHm31LC86+DfdrYFG1lqQjQHWHk51BWQI= \
  --lwd-url https://zsa.methyl.cc --json
```

Cross-check methods agree: `balanceRaw = 1000000`, `snapshotVerified = true`.
`verify-fixture` reports **13 checks, 0 failures**.
