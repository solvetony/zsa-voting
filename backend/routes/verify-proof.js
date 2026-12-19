import { fail, verifySignature } from '../lib/validation.js'
import { signingText } from '../lib/signing.js'

export default async function (app) {
  const { snapshot } = app
  app.post('/voting-api/zcash/verify-proof', async request => {
    const proof = request.body?.proof || request.body
    if (!proof || typeof proof !== 'object') fail('Missing proof')
    const kind = proof.kind || proof.proofKind
    const pi = proof.publicInputs || {}
    const checks = []

    checks.push({ name: 'proofKind', ok: kind === 'claim-v1' || kind === 'zk-v1', detail: String(kind) })
    checks.push({
      name: 'assetBase',
      ok: /^[0-9a-fA-F]{64}$/.test(String(pi.assetBase || '')),
      detail: String(pi.assetBase || '')
    })
    checks.push({
      name: 'weightRaw',
      ok: /^\d+$/.test(String(pi.weightRaw || '')),
      detail: String(pi.weightRaw || '')
    })

    if (Number.isSafeInteger(pi.snapshotHeight) && pi.snapshotHeight > 0) {
      try {
        const snap = await snapshot.get(pi.snapshotHeight)
        const a = String(pi.snapshotBlockHash || '').toLowerCase().replace(/^0x/, '')
        const b = String(snap.blockHash || '').toLowerCase().replace(/^0x/, '')
        const hashOk = !a || !b || a === b || a === b.split('').reverse().join('')
        checks.push({ name: 'snapshotBlockHash', ok: hashOk, detail: b.slice(0, 16) + '…' })
      } catch (error) {
        checks.push({ name: 'snapshotBlockHash', ok: false, detail: error.message })
      }
    }

    if (kind === 'zk-v1') {
      const hasProof = typeof proof.proof === 'string' && proof.proof.length >= 32
      checks.push({ name: 'halo2Proof', ok: hasProof, detail: hasProof ? 'present' : 'missing' })
    } else {
      try {
        verifySignature(signingText(pi), proof.signature, proof.signerPubkey, proof.address || 'tm')
        checks.push({ name: 'signature', ok: true, detail: 'ok' })
      } catch (error) {
        checks.push({ name: 'signature', ok: false, detail: error.message })
      }
    }

    const valid = checks.every(c => c.ok)
    return {
      valid,
      proofKind: kind,
      checks,
      weightRaw: pi.weightRaw || '0',
      noteCount: pi.noteCount ?? null,
      noteSetRoot: pi.noteSetRoot || pi.note_set_root || null
    }
  })
}
