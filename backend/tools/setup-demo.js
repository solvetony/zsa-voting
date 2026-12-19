#!/usr/bin/env node
/**
 * Demo setup: distribute small MULTI amounts to FE test addresses.
 *
 * Uses the on-chain MULTI token (already on-chain):
 *   assetBase 86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e
 *   history 500k@279492 → 750k@279494 → 250k@279517 (witness spend)
 *
 * Reads issuer material from tools/wallet.local.json (not committed).
 * Prints the distribution table for the FE demo.
 */
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

const here = dirname(fileURLToPath(import.meta.url))
const walletFile = process.env.ZSA_WALLET_FILE || join(here, 'wallet.local.json')
const demoFile = join(here, 'demo.json')

const { values } = parseArgs({
  options: {
    asset: { type: 'string', default: '86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e' },
    snapshot: { type: 'string', default: '279516' },
    json: { type: 'boolean' }
  }
})

const MULTI = {
  symbol: 'MULTI',
  assetBase: values.asset,
  assetDescHash: '86a6c5e1afd413815f9cbc4422401f48a463fa7d9e74ad20050fda898dbddb92',
  history: [
    { height: 279492, amount: 500000, event: 'first-issuance' },
    { height: 279494, amount: 250000, event: 're-issuance' },
    { height: 279517, amount: -500000, event: 'witness-spend' }
  ]
}

const TEST_VOTERS = [
  { name: 'alice', weightHint: '50000' },
  { name: 'bob', weightHint: '30000' },
  { name: 'carol', weightHint: '20000' }
]

async function main () {
  if (!existsSync(walletFile)) {
    console.error(`Missing ${walletFile}. Create it with the issuer mnemonic + fundingUtxo.`)
    console.error('  node tools/zsa.js init-wallet')
    console.error('  faucet: https://faucet.zsa.methyl.cc')
    process.exit(1)
  }
  const wallet = JSON.parse(await readFile(walletFile, 'utf8'))
  const snapshotHeight = Number(values.snapshot)
  const demo = {
    networkId: 'zsa',
    lwdUrl: process.env.ZSA_LWD_URL || 'https://zsa.methyl.cc',
    faucet: 'https://faucet.zsa.methyl.cc',
    asset: MULTI,
    snapshotHeight,
    space: {
      id: 'demo',
      name: 'ZSA Token Voting Demo',
      token: wallet.demoToken || 'MULTI',
      assetBase: MULTI.assetBase,
      decimals: 0
    },
    voters: TEST_VOTERS,
    issuer: {
      note: 'Issuer keys live in tools/wallet.local.json (gitignored). Not published.',
      fundingAddress: wallet.fundingAddress || wallet.address || null
    },
    fromScratch: {
      steps: [
        'Claim tZEC: https://faucet.zsa.methyl.cc (enter your tm… address)',
        'node tools/zsa.js init-wallet',
        'node tools/zsa.js issue --name MYVOTE --amount 1000000 --finalize --funding-utxo "WIF|txid:vout:value:script"',
        'node tools/zsa.js send --to <uregtest1…> --amount 50000'
      ]
    }
  }
  await mkdir(here, { recursive: true })
  await writeFile(demoFile, JSON.stringify(demo, null, 2) + '\n')
  console.log(`Wrote ${demoFile}`)
  console.log(`Demo token: ${MULTI.symbol} ${MULTI.assetBase}`)
  console.log(`Snapshot height: ${snapshotHeight}`)
  console.log('Test voters:', TEST_VOTERS.map(v => v.name).join(', '))
  console.log('')
  console.log('Distribute MULTI to voters via Zkool / zsa-history spend, or run:')
  console.log('  node tools/zsa.js send --asset <assetBase> --to <uregtest1…> --amount 50000')
  console.log('')
  console.log('Judge from scratch: faucet → init-wallet → issue → send (see demo.json fromScratch)')
  if (values.json) console.log(JSON.stringify(demo, null, 2))
}

main().catch(err => {
  console.error(err.message || err)
  process.exit(1)
})
