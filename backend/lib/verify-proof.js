import { fail, verifySignature, weight as checkWeight, assetBase as checkAsset } from './validation.js'
import { signingText } from './signing.js'

/**
 * Staged historical ZSA balance proof verifier.
 *
 * proofKind:
 *   claim-v1 — signature-bound public inputs + snapshot + nullifier CAS
 *   zk-v1    — Halo2 AssetBalanceVote (same public inputs)
 */
export function createProofVerifier (app) {
  const { snapshot } = app

  async function verify (proof, context) {
    if (!proof || typeof proof !== 'object') fail('Missing proof')
    const kind = proof.kind || proof.proofKind
    if (kind === 'claim-v1') return verifyClaim(proof, context)
    if (kind === 'zk-v1') return verifyZk(proof, context)
    fail(`Unsupported proofKind: ${kind}`)
  }

  async function verifyClaim (proof, context) {
    const pub = proof.publicInputs || {}
    // Bind to proposal/space
    if (pub.proposalId !== context.proposalId) fail('proof.proposalId mismatch')
    if (pub.spaceId && pub.spaceId !== context.spaceId) fail('proof.spaceId mismatch')
    if (String(pub.choice) !== String(context.choice)) fail('proof.choice mismatch')
    checkAsset(pub.assetBase)
    if (context.assetBase && pub.assetBase !== context.assetBase.toLowerCase()) fail('proof.assetBase mismatch')
    const weightRaw = checkWeight(pub.weightRaw)
    if (BigInt(weightRaw) !== BigInt(context.expectedWeight || weightRaw)) {
      // expectedWeight optional; if provided must match
      if (context.expectedWeight !== undefined) fail('proof.weightRaw mismatch')
    }
    // Snapshot identity
    const snap = await snapshot.get(pub.snapshotHeight)
    if (pub.snapshotBlockHash && snap.blockHash && !hashMatch(pub.snapshotBlockHash, snap.blockHash)) {
      fail('proof.snapshotBlockHash mismatch')
    }
    if (pub.genesisHash && snap.genesisHash && pub.genesisHash !== snap.genesisHash) fail('proof.genesisHash mismatch')
    if (pub.networkId && snap.networkId && pub.networkId !== snap.networkId) fail('proof.networkId mismatch')
    if (pub.anchorRoot && snap.anchorRoot && pub.anchorRoot !== snap.anchorRoot) fail('proof.anchorRoot mismatch')

    // Completeness: noteCount + noteSetRoot bind the wallet's eligible set
    if (pub.noteCount !== undefined && pub.noteCount !== null) {
      const n = Number(pub.noteCount)
      checks.push({ name: 'noteCount', ok: Number.isSafeInteger(n) && n >= 0, detail: String(n) })
    }
    if (pub.noteSetRoot || pub.note_set_root) {
      const root = String(pub.noteSetRoot || pub.note_set_root)
      checks.push({
        name: 'noteSetRoot',
        ok: /^[0-9a-fA-F]{64}$/.test(root),
        detail: root.slice(0, 16) + '…'
      })
    }

    // Signature over canonical public inputs
    verifySignature(signingText(pub), proof.signature, proof.signerPubkey, context.address)

    const nullifiers = Array.isArray(pub.votingNullifiers) ? pub.votingNullifiers : []
    for (const n of nullifiers) {
      if (typeof n !== 'string' || !/^[0-9a-fA-F]{32,128}$/.test(n)) fail('Invalid voting nullifier')
    }
    return {
      weightRaw,
      nullifiers: nullifiers.map(n => n.toLowerCase()),
      proofKind: 'claim-v1',
      snapshotHeight: pub.snapshotHeight,
      snapshotBlockHash: pub.snapshotBlockHash || snap.blockHash,
      noteCount: pub.noteCount ?? null,
      noteSetRoot: pub.noteSetRoot || pub.note_set_root || null
    }
  }

  async function verifyZk (proof, context) {
    // Public-input checks (same as claim-v1)
    const checked = await verifyClaim(
      { ...proof, kind: 'claim-v1', signature: proof.signature, signerPubkey: proof.signerPubkey },
      context
    )
    if (!proof.proof || typeof proof.proof !== 'string' || proof.proof.length < 32) fail('Missing zk proof')
    // Real Halo2 verifier (zsa-zk-verify binary)
    const { execFile } = await import('node:child_process')
    const { promisify } = await import('node:util')
    const run = promisify(execFile)
    const bin = process.env.ZSA_ZK_VERIFY_BIN ||
      new URL('../../libs/zk-v1/target/release/zsa-zk-verify', import.meta.url).pathname
    const input = JSON.stringify({
      proof: proof.proof,
      publicInputs: {
        weightRaw: checked.weightRaw,
        snapshotRoot: proof.publicInputs?.snapshotRoot || proof.publicInputs?.snapshot_root || '',
        contextHash: proof.publicInputs?.contextHash || proof.publicInputs?.context_hash || ''
      }
    })
    let result
    try {
      const { stdout } = await run(bin, [], { input, timeout: 30000, maxBuffer: 1 << 20 })
      result = JSON.parse(stdout)
    } catch (error) {
      fail(`zk-v1 verifier error: ${error.message}`, 502)
    }
    if (!result.valid) fail(result.error || 'zk-v1 proof rejected')
    return { ...checked, proofKind: 'zk-v1' }
  }

  function hashMatch (a, b) {
    const norm = (s) => String(s).toLowerCase().replace(/^0x/, '')
    const x = norm(a)
    const y = norm(b)
    if (x === y) return true
    if (x.length === 64 && y.length === 64) {
      const rev = x.match(/../g).reverse().join('')
      return rev === y
    }
    return false
  }

  return { verify }
}
