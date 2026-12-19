import { test } from 'node:test'
import assert from 'node:assert/strict'
import { generateKeyPairSync, createHash, createSign } from 'node:crypto'
import { APP, signingText, formatAmount } from '../lib/signing.js'
import { signedEnvelope, fail, zcashTAddress, publicKey as checkAddress } from '../lib/validation.js'
import { buildApp } from './helper.js'

function wallet () {
  const { publicKey, privateKey } = generateKeyPairSync('ec', { namedCurve: 'secp256k1' })
  const spki = publicKey.export({ format: 'der', type: 'spki' })
  const raw = spki.subarray(-65) // 0x04 || X || Y
  const x = raw.subarray(1, 33)
  const y = raw.subarray(33, 65)
  const prefix = (y[31] & 1) === 0 ? 0x02 : 0x03
  const signerPubkey = Buffer.concat([Buffer.from([prefix]), x]).toString('hex')
  const h160 = createHash('ripemd160').update(createHash('sha256').update(Buffer.from(signerPubkey, 'hex')).digest()).digest()
  const address = zcashTAddress(h160)
  return {
    address,
    signerPubkey,
    sign (value) {
      const data = { ...value, app: APP, timestamp: Math.floor(Date.now() / 1000) }
      const signer = createSign('sha256')
      signer.update(Buffer.from(signingText(data)))
      const sig = signer.sign(privateKey)
      return { data, address, signature: sig.toString('hex'), signerPubkey }
    }
  }
}

async function fixture (t) {
  const owner = wallet()
  const voter = wallet()
  const records = new Map()
  const pins = []
  let weight = '900719925474099300000'
  const assetBase = '86dc4b7b2414e33e4a648eeb8a265902a15707a202631afccba8a00c144c868e'
  const storage = {
    ready: true,
    async get (key) { return structuredClone(records.get(key) || null) },
    async put (key, value) {
      if (records.has(key)) fail('This record already exists', 409)
      records.set(key, structuredClone(value))
    },
    async list (prefix) {
      return {
        items: [...records].filter(([key]) => key.startsWith(prefix)).map(([, value]) => structuredClone(value)),
        cursor: null
      }
    },
    async pin (value) {
      pins.push(structuredClone(value))
      return 'bafy' + createHash('sha256').update(JSON.stringify(value)).digest('hex')
    }
  }
  const snapshot = {
    networkId: 'zsa',
    genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303',
    lwdUrl: 'https://zsa.methyl.cc',
    async get (height) {
      return {
        networkId: 'zsa',
        genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303',
        height,
        blockHash: '00'.repeat(32),
        blockHashBase64: 'AAAA',
        time: 0,
        anchorRoot: '11'.repeat(32),
        consensusBranchId: '77190ad8',
        chainName: 'test'
      }
    },
    async tip () {
      return { height: 279600, networkId: 'zsa', chainName: 'test', consensusBranchId: '77190ad8' }
    }
  }
  const app = await buildApp({
    storage,
    origin: 'http://localhost:5173',
    snapshot
  })
  t.after(() => app.close())
  async function post (url, payload) { return app.inject({ method: 'POST', url, payload }) }
  const network = {
    networks: [{ network: 'zcash', assets: [{ type: 'zsa', contract: owner.address, assetBase }] }]
  }
  const spaceEnvelope = owner.sign({
    action: 'space:create',
    id: 'example-space',
    name: 'Example',
    description: 'ZSA community',
    token: owner.address,
    assetBase,
    symbol: 'MULTI',
    decimals: 0,
    networksConfig: network
  })
  async function createSpace () { return post('/voting-api/spaces', spaceEnvelope) }
  async function createProposal (changes = {}, signer = owner) {
    const now = Math.floor(Date.now() / 1000)
    const envelope = signer.sign({
      action: 'proposal:create',
      space: 'example-space',
      networksConfig: network,
      title: 'Fund the next release?',
      content: 'Community proposal.',
      contentType: 'markdown',
      choiceType: 'single',
      choices: ['For', 'Against'],
      startDate: now - 1,
      endDate: now + 3600,
      snapshotHeights: { zcash: 279516 },
      realProposer: signer.address,
      proposerNetwork: 'zcash',
      version: '4',
      ...changes
    })
    return post('/voting-api/spaces/example-space/proposals', envelope)
  }
  function claimProof (proposalCid, choice = 0, weightRaw = weight) {
    const publicInputs = {
      version: 1,
      networkId: 'zsa',
      genesisHash: 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303',
      snapshotHeight: 279516,
      snapshotBlockHash: '00'.repeat(32),
      anchorRoot: '11'.repeat(32),
      assetBase,
      proposalId: proposalCid,
      choice,
      weightRaw,
      votingNullifiers: ['aa'.repeat(32)]
    }
    return voter.sign({ ...publicInputs, kind: 'claim-v1' })
  }
  function voteEnvelope (proposalCid, changes = {}, signer = voter, proof) {
    const p = proof || (() => {
      const signed = claimProof(proposalCid)
      return {
        kind: 'claim-v1',
        publicInputs: signed.data,
        signature: signed.signature,
        signerPubkey: signed.signerPubkey
      }
    })()
    return signer.sign({
      action: 'vote:create',
      space: 'example-space',
      proposalCid,
      choices: [0],
      remark: '',
      realVoter: signer.address,
      voterNetwork: 'zcash',
      version: '4',
      proof: p,
      ...changes
    })
  }
  return {
    app,
    storage,
    records,
    pins,
    owner,
    voter,
    assetBase,
    spaceEnvelope,
    createSpace,
    createProposal,
    voteEnvelope,
    claimProof,
    post,
    setWeight: value => { weight = value }
  }
}

test('Zcash t-addresses are accepted and Solana-style is rejected', () => {
  const signer = wallet()
  checkAddress(signer.address)
  assert.throws(() => checkAddress('not-an-address'), /Invalid Zcash address/)
  assert.throws(() => checkAddress('Ex894Uq9zi4vUK5w2UdZmFpqiD4krsMhE5HkPMjL6NRW'), /Invalid Zcash address/)
})

test('signatures bind the envelope and reject forged or stale data', () => {
  const signer = wallet()
  const envelope = signer.sign({ action: 'vote:create', voterNetwork: 'zcash', choices: [0], logo: 'excluded' })
  assert.equal(signedEnvelope(envelope, 'vote:create').address, signer.address)
  assert.equal(signingText(envelope.data), JSON.stringify(Object.fromEntries(Object.entries(envelope.data).filter(([key]) => key !== 'logo'))))
  assert.throws(() => signedEnvelope({ ...envelope, data: { ...envelope.data, choices: [1] } }, 'vote:create'), /Invalid signature/)
  assert.throws(() => signedEnvelope(envelope, 'space:create'), /Invalid signed action/)
  const stale = signer.sign({ action: 'vote:create', timestamp: 1 })
  stale.data.timestamp = 1
  assert.throws(() => signedEnvelope(stale, 'vote:create'), /expired/)
  assert.throws(() => signedEnvelope({ ...envelope, address: '../unsafe' }, 'vote:create'), /Invalid Zcash address/)
})

test('spaces store assetBase and reject mismatched token settings', async t => {
  const f = await fixture(t)
  const created = await f.createSpace()
  assert.equal(created.statusCode, 200)
  assert.equal(created.json().tokenInfo.assetBase, f.assetBase)
  assert.equal((await f.createSpace()).statusCode, 409)
  const invalid = f.owner.sign({
    ...f.spaceEnvelope.data,
    id: 'another-space',
    networksConfig: { networks: [{ network: 'zcash' }] }
  })
  assert.equal((await f.post('/voting-api/spaces', invalid)).statusCode, 400)
})

test('proposals pin zcash snapshot height and reject future snapshots', async t => {
  const f = await fixture(t)
  await f.createSpace()
  assert.equal((await f.createProposal({}, f.voter)).statusCode, 403)
  assert.equal((await f.createProposal({ snapshotHeights: { zcash: 999999 } })).statusCode, 400)
  assert.equal((await f.createProposal({ choices: ['For', 'for'] })).statusCode, 400)
  const proposal = await f.createProposal()
  assert.equal(proposal.statusCode, 200)
  assert.equal(proposal.json().data.snapshotHeight, 279516)
  assert.equal(proposal.json().data.snapshotBlockHash, '00'.repeat(32))
})

test('votes require a claim-v1 proof and tally exact integers', async t => {
  const f = await fixture(t)
  await f.createSpace()
  const proposal = (await f.createProposal()).json()
  const url = `/voting-api/spaces/example-space/proposals/${proposal.cid}/votes`
  const vote = f.voteEnvelope(proposal.cid)
  const response = await f.post(url, vote)
  assert.equal(response.statusCode, 200)
  assert.equal(response.json().weightRaw, '900719925474099300000')
  const result = (await f.app.inject(`/voting-api/spaces/example-space/proposals/${proposal.cid}`)).json()
  assert.equal(result.voteCount, 1)
  assert.equal(result.results[0].weightRaw, '900719925474099300000')
  assert.equal((await f.post(url, vote)).statusCode, 409)
  assert.equal(f.pins.at(-1).data.voterNetwork, 'zcash')
})

test('proof public inputs must match proposal choice and asset', async t => {
  const f = await fixture(t)
  await f.createSpace()
  const proposal = (await f.createProposal()).json()
  const url = `/voting-api/spaces/example-space/proposals/${proposal.cid}/votes`
  const badChoice = f.voteEnvelope(proposal.cid, {}, f.voter, (() => {
    const signed = f.claimProof(proposal.cid, 1)
    return { kind: 'claim-v1', publicInputs: signed.data, signature: signed.signature, signerPubkey: signed.signerPubkey }
  })())
  assert.equal((await f.post(url, badChoice)).statusCode, 400)
  const badAsset = f.voteEnvelope(proposal.cid, {}, f.voter, (() => {
    const signed = f.claimProof(proposal.cid, 0)
    signed.data.assetBase = 'ff'.repeat(32)
    return { kind: 'claim-v1', publicInputs: signed.data, signature: signed.signature, signerPubkey: signed.signerPubkey }
  })())
  assert.equal((await f.post(url, badAsset)).statusCode, 400)
  assert.equal([...f.records.keys()].some(key => key.startsWith('votes/')), false)
})

test('conditional storage writes stop concurrent double votes', async t => {
  const f = await fixture(t)
  await f.createSpace()
  const proposal = (await f.createProposal()).json()
  const url = `/voting-api/spaces/example-space/proposals/${proposal.cid}/votes`
  const envelope = f.voteEnvelope(proposal.cid)
  const responses = await Promise.all([f.post(url, envelope), f.post(url, envelope)])
  assert.deepEqual(responses.map(response => response.statusCode).sort(), [200, 409])
})

test('closed voting and missing proof do not produce votes', async t => {
  const f = await fixture(t)
  await f.createSpace()
  const proposal = (await f.createProposal()).json()
  const url = `/voting-api/spaces/example-space/proposals/${proposal.cid}/votes`
  const noProof = f.voteEnvelope(proposal.cid, { proof: undefined })
  assert.equal((await f.post(url, noProof)).statusCode, 400)
  f.records.get(`proposals/example-space/${proposal.cid}.json`).data.endDate = 1
  assert.equal((await f.post(url, f.voteEnvelope(proposal.cid))).statusCode, 409)
})

test('snapshot route and status report zcash network', async t => {
  const f = await fixture(t)
  const status = (await f.app.inject('/voting-api/status')).json()
  assert.equal(status.storageReady, true)
  assert.equal(status.networkId, 'zsa')
  const snap = (await f.app.inject('/voting-api/zcash/snapshot/279516')).json()
  assert.equal(snap.height, 279516)
  assert.equal(snap.genesisHash, 'b72ba74341f9078f8e34b87252ac91075d01d99529ce597d39adab8b256e5303')
  assert.equal(formatAmount('1', 0), '1')
  assert.equal(formatAmount('100', 0), '100')
})
