#!/usr/bin/env node
/**
 * ZSA test-token tooling (wraps zsa-history Rust CLI).
 *
 * Judge-from-scratch:
 *   1. Claim tZEC at https://faucet.zsa.methyl.cc  (paste your tm… address)
 *   2. node tools/zsa.js init-wallet
 *   3. node tools/zsa.js issue --name MYVOTE --amount 1000000 --finalize
 *   4. node tools/zsa.js send --to uregtest1… --amount 50000
 *
 * Demo path (existing MULTI token): node tools/setup-demo.js
 */
import { parseArgs } from 'node:util'
import { writeFile, readFile, mkdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createZsaCli } from '../lib/zsa-cli.js'

const here = dirname(fileURLToPath(import.meta.url))
const walletFile = process.env.ZSA_WALLET_FILE || join(here, 'wallet.local.json')

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    name: { type: 'string' },
    amount: { type: 'string' },
    asset: { type: 'string' },
    to: { type: 'string' },
    height: { type: 'string' },
    finalize: { type: 'boolean' },
    reissue: { type: 'boolean' },
    'desc-hash': { type: 'string' },
    'funding-utxo': { type: 'string' },
    mnemonic: { type: 'string' },
    json: { type: 'boolean' }
  }
})
const cmd = positionals[0]
const zsa = createZsaCli()

async function loadWallet () {
  if (!existsSync(walletFile)) {
    console.error(`No wallet at ${walletFile}. Run: node tools/zsa.js init-wallet`)
    process.exit(1)
  }
  return JSON.parse(await readFile(walletFile, 'utf8'))
}

async function initWallet () {
  const { generateMnemonic } = await import('bip39')
  // Prefer the Rust issuer if available; else emit a mnemonic + note faucet next steps.
  const mnemonic = values.mnemonic || generateMnemonic(128)
  const wallet = {
    mnemonic,
    network: 'zsa',
    lwdUrl: process.env.ZSA_LWD_URL || 'https://zsa.methyl.cc',
    faucet: 'https://faucet.zsa.methyl.cc',
    note: 'Disposable testnet wallet. Fund the tm address via the faucet, then run issue.'
  }
  await mkdir(dirname(walletFile), { recursive: true })
  await writeFile(walletFile, JSON.stringify(wallet, null, 2) + '\n')
  console.log(`Wrote ${walletFile}`)
  console.log('Mnemonic:', mnemonic)
  console.log('')
  console.log('Next:')
  console.log('  1. Get a tm… address (from Zkool/zsa-history or your wallet) and fund it:')
  console.log('     https://faucet.zsa.methyl.cc')
  console.log('  2. Build funding utxo string: WIF|txid:vout:valueZat:scriptHex')
  console.log('  3. node tools/zsa.js issue --name MYVOTE --amount 1000000 --finalize --funding-utxo "…"')
}

async function issue () {
  const w = values.mnemonic ? { mnemonic: values.mnemonic } : await loadWallet()
  const funding = values['funding-utxo'] || w.fundingUtxo
  const out = await zsa.issue({
    mnemonic: w.mnemonic,
    assetName: values.name,
    amountRaw: values.amount,
    finalize: Boolean(values.finalize),
    reissue: Boolean(values.reissue),
    descHash: values['desc-hash'],
    fundingUtxo: funding
  })
  print(out)
}

async function send () {
  // ZSA transfers use the witness spend path (zsa-history spend).
  const w = await loadWallet()
  const out = await zsa.spend({
    mnemonic: w.mnemonic,
    assetBaseHex: values.asset,
    assetDescHashHex: w.assetDescHash || values['desc-hash'],
    ikHex: w.ik || '',
    note: w.note || {},
    payRaw: Number(values.amount),
    payDiversifier: 1,
    fundingUtXo: values['funding-utxo'] || w.fundingUtxo,
    lwdUrl: zsa.lwdUrl,
    dryRun: false,
    scanFrom: w.scanFrom || 0
  })
  print(out)
}

async function info () {
  print(await zsa.networkInfo())
}

function print (obj) {
  if (values.json !== false) console.log(JSON.stringify(obj, null, 2))
  else console.log(obj)
}

const commands = {
  'init-wallet': initWallet,
  issue,
  send,
  balance: async () => print(await zsa.balance({
    walletDb: values.asset || 'wallet.db',
    account: 1,
    assetId: values.asset,
    height: values.height,
    blockHash: values['desc-hash']
  })),
  'network-info': info
}

if (!commands[cmd]) {
  console.error('Usage: node tools/zsa.js <init-wallet|issue|send|balance|network-info> [options]')
  console.error('  faucet: https://faucet.zsa.methyl.cc')
  process.exit(1)
}
commands[cmd]().catch(err => {
  console.error(err.message || err)
  process.exit(1)
})
