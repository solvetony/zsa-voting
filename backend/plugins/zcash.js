import fp from 'fastify-plugin'
import { createSnapshot } from '../lib/zcash-snapshot.js'
import { createProofVerifier } from '../lib/verify-proof.js'
import { createNullifierRegistry } from '../lib/nullifier-registry.js'
import { createZsaCli } from '../lib/zsa-cli.js'

export default fp(async (fastify, options) => {
  const snapshot = options.snapshot || createSnapshot()
  fastify.decorate('snapshot', snapshot)
  fastify.decorate('zsa', createZsaCli())
  fastify.decorate('verifyProof', createProofVerifier(fastify))
  fastify.decorate('nullifiers', createNullifierRegistry(fastify))
}, { name: 'zcash', dependencies: ['storage'] })
