import { test, expect } from '@playwright/test'
import { createHash, generateKeyPairSync } from 'node:crypto'

const ASSET_BASE = '86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e'
const SNAPSHOT = 279516
const PROPOSAL_CID = 'bafy' + 'a'.repeat(60)
const SPACE_ID = 'demo'

function walletKeys () {
  const { publicKey, privateKey } = generateKeyPairSync('ec', { namedCurve: 'secp256k1' })
  const spki = publicKey.export({ format: 'der', type: 'spki' })
  const raw = spki.subarray(-65)
  const x = raw.subarray(1, 33)
  const y = raw.subarray(33, 65)
  const prefix = (y[31] & 1) === 0 ? 0x02 : 0x03
  const signerPubkey = Buffer.concat([Buffer.from([prefix]), x]).toString('hex')
  const h160 = createHash('ripemd160').update(createHash('sha256').update(Buffer.from(signerPubkey, 'hex')).digest()).digest()
  const address = taddr(h160)
  return { privateKey, signerPubkey, address }
}

function taddr (h160) {
  const payload = Buffer.concat([Buffer.from([0x1d, 0x25]), Buffer.from(h160)])
  const checksum = createHash('sha256').update(createHash('sha256').update(payload).digest()).digest().subarray(0, 4)
  return b58(Buffer.concat([payload, checksum]))
}

function b58 (data) {
  const alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'
  let n = 0n
  for (const b of data) n = (n << 8n) + BigInt(b)
  let out = ''
  while (n > 0n) {
    out = alphabet[Number(n % 58n)] + out
    n /= 58n
  }
  for (const b of data) {
    if (b === 0) out = '1' + out
    else break
  }
  return out
}

const space = {
  data: {
    id: SPACE_ID,
    name: 'ZSA Token Voting Demo',
    description: 'Token-weighted governance for MULTI.',
    token: 'tmQzgsihh9cDNMukWkcVHJHADvig1nEqzd9',
    assetBase: ASSET_BASE,
    symbol: 'MULTI',
    decimals: 0
  },
  address: 'tmQzgsihh9cDNMukWkcVHJHADvig1nEqzd9',
  tokenInfo: { assetBase: ASSET_BASE, symbol: 'MULTI', decimals: 0 },
  cid: 'bafy' + 'b'.repeat(60)
}

const proposal = {
  data: {
    title: 'Fund community tooling?',
    content: 'Should the community fund the next release?',
    choices: ['For', 'Against'],
    startDate: Math.floor(Date.now() / 1000) - 60,
    endDate: Math.floor(Date.now() / 1000) + 86400,
    snapshotHeight: SNAPSHOT,
    snapshotHeights: { zcash: SNAPSHOT },
    snapshotBlockHash: '00'.repeat(32),
    anchorRoot: '11'.repeat(32),
    genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303'
  },
  cid: PROPOSAL_CID,
  address: space.address,
  voteCount: 2,
  results: [
    { choice: 'For', weightRaw: '50000', weight: '50000' },
    { choice: 'Against', weightRaw: '20000', weight: '20000' }
  ]
}

async function installZconnect (page, keys) {
  await page.addInitScript(({ address, signerPubkey }) => {
    window.zconnect = {
      isZconnect: true,
      async requestAccounts () { return [address] },
      async getAccounts () { return [address] },
      async getNetwork () { return { networkId: 'zsa' } },
      async signMessage () {
        return { signature: '11'.repeat(71), signerPubkey }
      },
      async proveHistoricalAssetBalance (req) {
        const publicInputs = {
          version: 1,
          networkId: 'zsa',
          genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303',
          snapshotHeight: req.snapshotHeight,
          snapshotBlockHash: req.snapshotBlockHash || '00'.repeat(32),
          anchorRoot: req.anchorRoot || '11'.repeat(32),
          assetBase: req.assetBase,
          proposalId: req.proposalId,
          choice: req.choice,
          weightRaw: '50000',
          votingNullifiers: []
        }
        return {
          kind: 'claim-v1',
          publicInputs,
          signature: '22'.repeat(71),
          signerPubkey,
          weightRaw: '50000',
          nullifiers: []
        }
      }
    }
  }, { address: keys.address, signerPubkey: keys.signerPubkey })
}

async function mockApi (page, keys, { submitted }) {
  await page.route('**/voting-api/status', route => route.fulfill({
    json: { storageReady: true, networkId: 'zsa', lwdUrl: 'https://zsa.methyl.cc' }
  }))
  await page.route('**/voting-api/spaces', route => {
    if (route.request().method() === 'POST') {
      return route.fulfill({ json: space })
    }
    return route.fulfill({ json: { items: [space], cursor: null } })
  })
  await page.route('**/voting-api/spaces/demo', route => route.fulfill({ json: space }))
  await page.route('**/voting-api/spaces/demo/proposals', route => {
    if (route.request().method() === 'POST') return route.fulfill({ json: proposal })
    return route.fulfill({ json: { items: [proposal], cursor: null } })
  })
  await page.route(`**/voting-api/spaces/demo/proposals/${PROPOSAL_CID}`, route => route.fulfill({ json: proposal }))
  await page.route(`**/voting-api/spaces/demo/proposals/${PROPOSAL_CID}/votes`, async route => {
    if (route.request().method() === 'POST') {
      submitted.value = route.request().postDataJSON()
      return route.fulfill({ json: { ...submitted.value, cid: PROPOSAL_CID, weightRaw: '50000', decimals: 0 } })
    }
    return route.fulfill({ json: { items: [], cursor: null } })
  })
  await page.route('**/voting-api/zcash/tip', route => route.fulfill({ json: { height: 279600, networkId: 'zsa' } }))
  await page.route('**/voting-api/zcash/snapshot/**', route => route.fulfill({
    json: {
      networkId: 'zsa',
      genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303',
      height: SNAPSHOT,
      blockHash: '00'.repeat(32),
      anchorRoot: '11'.repeat(32)
    }
  }))
}

test('spaces list shows ZSA demo space', async ({ page }) => {
  const keys = walletKeys()
  const submitted = { value: null }
  await mockApi(page, keys, { submitted })
  await installZconnect(page, keys)
  await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Spaces' })).toBeVisible()
  await expect(page.getByText('ZSA Token Voting Demo')).toBeVisible()
})

test('proposal page shows MULTI snapshot and vote panel', async ({ page }) => {
  const keys = walletKeys()
  const submitted = { value: null }
  await mockApi(page, keys, { submitted })
  await installZconnect(page, keys)
  await page.goto(`/#/spaces/${SPACE_ID}/proposals/${PROPOSAL_CID}`)
  await expect(page.getByRole('heading', { name: 'Fund community tooling?' })).toBeVisible()
  await expect(page.getByText(/MULTI|ZSA token/).first()).toBeVisible()
  await expect(page.getByRole('button', { name: /Sign & vote|Connect to vote/ })).toBeVisible()
})

test('vote with claim-v1 proof records a receipt', async ({ page }) => {
  const keys = walletKeys()
  const submitted = { value: null }
  await mockApi(page, keys, { submitted })
  await installZconnect(page, keys)
  // Patch signMessage to actually sign via page-side precomputed? Use mock signature strings.
  await page.goto(`/#/spaces/${SPACE_ID}/proposals/${PROPOSAL_CID}`)
  await page.getByRole('button', { name: 'Connect wallet' }).click()
  await page.getByRole('radio', { name: 'For', exact: true }).check()
  await expect(page.getByRole('button', { name: /Sign & vote/ })).toBeEnabled()
  await page.getByRole('button', { name: /Sign & vote/ }).click()
  await expect(page.getByText('Your vote is recorded.')).toBeVisible()
  expect(submitted.value).toBeTruthy()
  expect(submitted.value.data.voterNetwork).toBe('zcash')
  expect(submitted.value.data.proof.kind).toBe('claim-v1')
  expect(submitted.value.data.proof.publicInputs.assetBase).toBe(ASSET_BASE)
  expect(submitted.value.data.proof.publicInputs.snapshotHeight).toBe(SNAPSHOT)
})
