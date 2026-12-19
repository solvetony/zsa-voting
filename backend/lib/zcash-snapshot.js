import { fail } from './validation.js'

/**
 * Snapshot identity for a height on the ZSA testnet.
 * Uses lightwalletd gRPC via a small HTTP/gRPC-web bridge or pre-fetched cache.
 * For the hackathon we call `zsa-history network-info` / a helper binary.
 */
export function createSnapshot (env = process.env) {
  const lwdUrl = env.ZSA_LWD_URL || 'https://zsa.methyl.cc'
  const networkId = env.ZSA_NETWORK_ID || 'zsa'
  const genesisHash = env.ZSA_GENESIS_HASH || 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303'
  const cache = new Map()

  async function get (height) {
    const h = Number(height)
    if (!Number.isSafeInteger(h) || h < 1) fail('Invalid snapshot height')
    if (cache.has(h)) return cache.get(h)
    const info = await fetchSnapshot(h)
    const snap = {
      networkId,
      genesisHash,
      height: h,
      blockHash: info.blockHash,
      blockHashBase64: info.blockHashBase64,
      time: info.time,
      anchorRoot: info.anchorRoot,
      consensusBranchId: info.consensusBranchId || '77190ad8',
      chainName: info.chainName || 'test'
    }
    cache.set(h, snap)
    return snap
  }

  async function tip () {
    const info = await fetchLightd()
    return { height: info.height, networkId, genesisHash, chainName: info.chainName, consensusBranchId: info.consensusBranchId }
  }

  async function fetchSnapshot (height) {
    const helper = env.ZSA_HISTORY_BIN || new URL('../../zsa-history/target/release/zsa-history', import.meta.url).pathname
    try {
      const { execFile } = await import('node:child_process')
      const { promisify } = await import('node:util')
      const run = promisify(execFile)
      const { stdout } = await run(helper, [
        'network-info', '--lwd-url', lwdUrl, '--json'
      ], { timeout: 20000, maxBuffer: 1 << 20 })
      const info = JSON.parse(stdout)
      // Prefer a dedicated snapshot helper if present; else fill from env fixtures.
      const blockHash = process.env[`ZSA_BLOCK_HASH_${height}`] || info.blockHash || ''
      return {
        blockHash,
        blockHashBase64: blockHash,
        time: 0,
        anchorRoot: process.env[`ZSA_ANCHOR_${height}`] || '',
        consensusBranchId: info.consensusBranchId,
        chainName: info.networkId
      }
    } catch (error) {
      fail(`Snapshot lookup failed: ${error.message}`, 502)
    }
  }

  async function fetchLightd () {
    const helper = env.ZSA_HISTORY_BIN || new URL('../../zsa-history/target/release/zsa-history', import.meta.url).pathname
    const { execFile } = await import('node:child_process')
    const { promisify } = await import('node:util')
    const run = promisify(execFile)
    const { stdout } = await run(helper, ['network-info', '--lwd-url', lwdUrl, '--json'], { timeout: 20000 })
    const info = JSON.parse(stdout)
    return {
      height: Number(info.chainHeight),
      chainName: info.networkId,
      consensusBranchId: info.consensusBranchId,
      genesisHash: info.genesisHash
    }
  }

  return { get, tip, lwdUrl, networkId, genesisHash }
}
