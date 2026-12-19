import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { writeFile, unlink } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { fail } from './validation.js'

const run = promisify(execFile)

export function createZsaCli (env = process.env) {
  const bin = env.ZSA_HISTORY_BIN || new URL('../../zsa-history/target/release/zsa-history', import.meta.url).pathname
  const lwdUrl = env.ZSA_LWD_URL || 'https://zsa.methyl.cc'

  async function exec (args, { timeout = 120000 } = {}) {
    try {
      const { stdout } = await run(bin, args, { timeout, maxBuffer: 8 << 20 })
      return stdout
    } catch (error) {
      fail(`zsa-history ${args[0] || ''} failed: ${error.stderr || error.message}`, 502)
    }
  }

  async function networkInfo () {
    return JSON.parse(await exec(['network-info', '--lwd-url', lwdUrl, '--json']))
  }

  async function issue ({ mnemonic, assetName, amountRaw, finalize = false, fundingUtxo, reissue = false, descHash }) {
    const args = [
      'issue', '--mnemonic', mnemonic, '--asset-name', assetName,
      '--amount-raw', String(amountRaw), '--lwd-url', lwdUrl, '--json'
    ]
    if (finalize) args.push('--finalize')
    if (reissue) args.push('--reissue')
    if (descHash) args.push('--desc-hash', descHash)
    if (fundingUtxo) args.push('--funding-utxo', fundingUtxo)
    return JSON.parse(await exec(args, { timeout: 180000 }))
  }

  async function spend (request) {
    const file = join(tmpdir(), `zsa-spend-${randomUUID()}.json`)
    await writeFile(file, JSON.stringify(request))
    try {
      return JSON.parse(await exec(['spend', '--request', file, '--json'], { timeout: 180000 }))
    } finally {
      await unlink(file).catch(() => {})
    }
  }

  async function balance ({ walletDb, account, assetId, height, blockHash }) {
    const args = [
      'balance', '--wallet-db', walletDb, '--account', String(account),
      '--asset-id', assetId, '--height', String(height), '--json'
    ]
    if (blockHash) args.push('--block-hash', blockHash)
    if (!process.env.ZSA_ONLINE) args.push('--offline')
    else args.push('--lwd-url', lwdUrl)
    return JSON.parse(await exec(args))
  }

  return { exec, networkInfo, issue, spend, balance, bin, lwdUrl }
}
