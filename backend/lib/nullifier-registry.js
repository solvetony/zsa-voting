import { fail } from './validation.js'

/**
 * Per-proposal voting-nullifier registry (prevents double votes).
 * Uses S3 conditional writes: key = nullifiers/{space}/{proposal}/{nf}.json
 */
export function createNullifierRegistry (app) {
  const { storage } = app

  async function reserve (spaceId, proposalId, nullifiers, voter) {
    const reserved = []
    try {
      for (const nf of nullifiers) {
        const key = `nullifiers/${spaceId}/${proposalId}/${nf}.json`
        const existing = await storage.get(key)
        if (existing) {
          if (existing.voter !== voter) fail('Voting nullifier already used', 409)
          continue
        }
        await storage.put(key, { voter, at: Math.floor(Date.now() / 1000), nf })
        reserved.push(key)
      }
    } catch (error) {
      for (const key of reserved) {
        try { await storage.put(key + '.released', { released: true }) } catch {}
      }
      throw error
    }
    return reserved
  }

  return { reserve }
}
