# Real Orchard witness spend of a ZSA note (MULTI)

Spent the 500,000 MULTI note created at height 279492 via a Merkle-authenticated
Orchard spend. Historical balance reconstructed by `zsa-history` (methods A+B).

| Height | balanceRaw | Event |
|---:|---:|---|
| 279491 | 0 | before first mint |
| 279492 | 500000 | first issuance |
| 279494 | 750000 | re-issue +250000 |
| 279516 | 750000 | before spend |
| **279517** | **250000** | **witness spend of 500000** |

Live at 279517 (`snapshotVerified: true`):

```
balanceRaw: 250000
crossCheck: received 750000 - spent 500000 = 250000 (match)
eligibleNoteCount: 3   # remaining 250k + zero-value ref notes
```

## Spend evidence

| Field | Value |
|---|---|
| Txid | `61243529c1bbd48848961daec525b4c80b2ac31ecbe5386f44e5c87c69b31dfe` |
| Height | **279517** |
| Block hash | `GVdJbQ9Y/LyNPkvljBBMaPq/RAnV7JaOAEbznSzF6AA=` |
| Note position | 2054 |
| Note cmx | `5b4bb09683e4a8a9f230b986992f7ba8cf5358e967aa055f2cb4abae051d9f2e` |
| Nullifier | `7b5166d9c5875b668dc9f6063a57c7f31f7c0add8b24bde142ca9ee49ec25236` |
| Anchor | `36277be6fa67d1ee0c584103156b74a2e41a2f02855760a76da78a53e457ee39` |
| Tx size | 6,373 bytes |

## Witness construction

1. `GetTreeState` frontier at `scan_from-1` (`CommitmentTreeFrontier`)
2. Replay subsequent compact cmx (actions + issuance notes)
3. `IncrementalWitness` at our note position, updated as later leaves append
4. `add_orchard_spend(fvk, note, merkle_path)` → PCZT prove/sign/extract

## Balance change

Before (279516): **750,000** MULTI  
After (279517): **250,000** MULTI  

The 500,000 note is spent (nullifier on-chain); the 250,000 re-issue note remains.
