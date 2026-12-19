/**
 * One-click proof validation (same UX as IPFS receipt check).
 * Supports claim-v1 (signature + snapshot) and zk-v1 (Halo2 via backend).
 */

import { verifySignatureShape } from './signing.js'

export function proofSummary (proof) {
  const pi = proof?.publicInputs || {}
  return {
    kind: proof?.kind || proof?.proofKind || 'unknown',
    assetBase: pi.assetBase || '',
    snapshotHeight: pi.snapshotHeight,
    snapshotBlockHash: pi.snapshotBlockHash || '',
    proposalId: pi.proposalId || '',
    choice: pi.choice,
    weightRaw: pi.weightRaw || proof?.weightRaw || '0',
    nullifierCount: (pi.votingNullifiers || proof?.nullifiers || []).length,
    noteCount: pi.noteCount ?? pi.note_count ?? null,
    noteSetRoot: pi.noteSetRoot || pi.note_set_root || ''
  }
}

/** Local + network checks. Returns { valid, checks: [{name, ok, detail}] } */
export async function verifyProof (proof, { apiBase = '' } = {}) {
  const checks = []
  const push = (name, ok, detail = '') => checks.push({ name, ok, detail })

  try {
    if (!proof || typeof proof !== 'object') {
      push('shape', false, 'Missing proof object')
      return { valid: false, checks, summary: null }
    }
    const summary = proofSummary(proof)
    push('proofKind', summary.kind === 'claim-v1' || summary.kind === 'zk-v1', summary.kind)

    const pi = proof.publicInputs || {}
    push('assetBase', /^[0-9a-fA-F]{64}$/.test(String(pi.assetBase || '')), String(pi.assetBase || '').slice(0, 16) + '…')
    push('snapshotHeight', Number.isSafeInteger(pi.snapshotHeight) && pi.snapshotHeight > 0, String(pi.snapshotHeight))
    push('weightRaw', /^\d+$/.test(String(pi.weightRaw || '')), String(pi.weightRaw || ''))

    // Completeness: wallet note-set commitment binds all eligible notes
    const noteCount = pi.noteCount ?? pi.note_count
    if (noteCount !== undefined && noteCount !== null) {
      const n = Number(noteCount)
      push('noteCount', Number.isSafeInteger(n) && n >= 0, String(n))
    }
    const setRoot = pi.noteSetRoot || pi.note_set_root
    if (setRoot) {
      push('noteSetRoot', /^[0-9a-fA-F]{64}$/.test(String(setRoot)), String(setRoot).slice(0, 16) + '…')
    }

    if (summary.kind === 'claim-v1') {
      const sigOk = verifySignatureShape(proof.signature, proof.signerPubkey)
      push('signature', sigOk, sigOk ? 'secp256k1 compact/DER' : 'malformed')
      // Optional: snapshot identity vs backend
      if (apiBase && summary.snapshotHeight) {
        try {
          const response = await fetch(`${apiBase}/voting-api/zcash/snapshot/${summary.snapshotHeight}`, {
            signal: AbortSignal.timeout(10000)
          })
          const snap = await response.json()
          const hashOk = !pi.snapshotBlockHash || !snap.blockHash ||
            String(pi.snapshotBlockHash).toLowerCase().replace(/^0x/, '') ===
            String(snap.blockHash).toLowerCase().replace(/^0x/, '') ||
            String(pi.snapshotBlockHash).toLowerCase().replace(/^0x/, '') ===
            String(snap.blockHash).toLowerCase().replace(/^0x/, '').split('').reverse().join('')
          push('snapshotBlockHash', hashOk, snap.blockHash ? String(snap.blockHash).slice(0, 16) + '…' : 'n/a')
          push('genesisHash', !pi.genesisHash || !snap.genesisHash || pi.genesisHash === snap.genesisHash, String(snap.genesisHash || '').slice(0, 16) + '…')
        } catch (e) {
          push('snapshotBlockHash', false, e.message || 'snapshot lookup failed')
        }
      } else {
        push('snapshotBlockHash', true, 'skipped (offline)')
      }
    } else if (summary.kind === 'zk-v1') {
      // Delegate to backend Halo2 verifier when available
      if (apiBase && proof.proof) {
        try {
          const response = await fetch(`${apiBase}/voting-api/zcash/verify-proof`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ proof }),
            signal: AbortSignal.timeout(30000)
          })
          const result = await response.json()
          push('halo2', Boolean(result.valid), result.error || (result.valid ? 'Halo2 ok' : 'rejected'))
        } catch (e) {
          push('halo2', false, e.message || 'verifier unavailable')
        }
      } else {
        push('halo2', Boolean(proof.proof), proof.proof ? 'proof present (verify on backend)' : 'missing proof bytes')
      }
    }

    const valid = checks.every(c => c.ok)
    return { valid, checks, summary }
  } catch (error) {
    push('error', false, error.message)
    return { valid: false, checks, summary: null }
  }
}
