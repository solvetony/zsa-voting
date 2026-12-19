# Real ZSA balance series — MULTI

Two mints of the **same** asset (`assetBase = 86dc4b7b…c868e`) at different heights.
Historical balances reconstructed by `zsa-history` (Method A + B agree at every point).

| Height | Expected | Actual | Event |
|---:|---:|---:|---|
| 279491 | 0 | **0** | before first mint |
| 279492 | 500000 | **500000** | first issuance 500000 |
| 279493 | 500000 | **500000** | no change |
| 279494 | 750000 | **750000** | re-issuance +250000 |

## Chain evidence

| | First mint | Re-issue |
|---|---|---|
| Txid | `2f24f6c8b5febbe3e11e65a6d5cf3771b0b2ccc074bfd565b6f2288207bf001a` | `b9bf6dfeec270e52263a6234822f9388dc4342aa305def1ef5e6e5eb74dbaa1b` |
| Height | **279492** | **279494** |
| Block hash | `LFLtht7GUXlfEvC1H8UYyZ8oS2tA/M3pJTa/+H2y2gE=` | `j3vaetD0NhbnP3HyjsUTg/0F0Caq2nc/ojUBaTVeJwM=` |
| issuedAmount | 500000 | 250000 |
| assetDescHash | `86a6c5e1afd413815f9cbc4422401f48a463fa7d9e74ad20050fda898dbddb92` | same |

## Reproduce

```bash
zsa-history balance --wallet-db fixtures/multi_history.db --account 1 \
  --asset-id 86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e \
  --height 279494 --block-hash j3vaetD0NhbnP3HyjsUTg/0F0Caq2nc/ojUBaTVeJwM= \
  --lwd-url https://zsa.methyl.cc --json
```

`crossCheck.matches = true`, `snapshotVerified = true`.
