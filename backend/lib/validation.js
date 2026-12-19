import { createPublicKey, createVerify, createHash } from 'node:crypto'
import { APP, signingText } from './signing.js'

export function fail (message, statusCode = 400) {
  throw Object.assign(new Error(message), { statusCode })
}

const UA = /^(uregtest1|u1|utest1)[0-9a-z]{20,250}$/
const TADDR = /^(tm|t2|t1|n)[1-9A-HJ-NP-Za-km-z]{25,40}$/
const SAPLING = /^(zregtestsapling1|zs1|ztestsapling1)[0-9a-z]{20,250}$/

export function publicKey (address) {
  if (typeof address !== 'string') fail('Invalid Zcash address')
  if (UA.test(address) || TADDR.test(address) || SAPLING.test(address)) return address
  fail('Invalid Zcash address (expect uregtest1…, zregtestsapling1…, or tm…)')
}

export function assetBase (value) {
  if (typeof value !== 'string' || !/^[0-9a-fA-F]{64}$/.test(value)) fail('Invalid assetBase (32-byte hex)')
  return value.toLowerCase()
}

export function identifier (value) {
  if (typeof value !== 'string' || !/^[a-z0-9][a-z0-9-]{2,47}$/.test(value)) fail('Use 3-48 lowercase letters, numbers, or hyphens for the space ID')
  return value
}

export function cid (value) {
  if (typeof value !== 'string' || !/^[a-zA-Z0-9]{20,128}$/.test(value)) fail('Invalid proposal ID')
  return value
}

export function text (value, label, max) {
  if (typeof value !== 'string' || !value.trim() || value.length > max) fail(`Invalid ${label}`)
}

export function weight (value) {
  if (typeof value !== 'string' || !/^\d{1,80}$/.test(value) || BigInt(value) === 0n) fail('Invalid voting weight')
  return value
}

/**
 * Signature scheme for envelopes and claim-v1 proofs.
 * signerPubkey is a 33-byte compressed secp256k1 pubkey (hex).
 * signature is 64-byte compact or 65-byte recoverable secp256k1 (hex).
 */
export function signedEnvelope (envelope, action, now = Date.now()) {
  const { data, address, signature, signerPubkey } = envelope || {}
  publicKey(address)
  if (!data || typeof data !== 'object' || Array.isArray(data) || data.app !== APP || data.action !== action) fail('Invalid signed action')
  if (!Number.isSafeInteger(data.timestamp) || Math.abs(now / 1000 - data.timestamp) > 600) fail('Signature expired; sign again')
  verifySignature(signingText(data), signature, signerPubkey, address)
  return { data, address, signature, signerPubkey, version: '2' }
}

export function verifySignature (message, signature, signerPubkey, address) {
  if (typeof signature !== 'string' || !/^[a-f0-9]{128,144}$/i.test(signature)) fail('Invalid signature')
  if (typeof signerPubkey !== 'string' || !/^0(2|3)[0-9a-fA-F]{64}$/.test(signerPubkey)) fail('Invalid signerPubkey')
  // Bind: t-addr must be the P2PKH of the compressed pubkey.
  if (TADDR.test(address)) {
    const h160 = createHash('ripemd160').update(createHash('sha256').update(Buffer.from(signerPubkey, 'hex')).digest()).digest()
    const expected = zcashTAddress(h160)
    if (expected !== address) fail('signerPubkey does not match Zcash t-address')
  }
  try {
    const key = createPublicKey({
      key: Buffer.concat([Buffer.from('3036301006072a8648ce3d020106052b8104000a032200', 'hex'), Buffer.from(signerPubkey, 'hex')]),
      format: 'der',
      type: 'spki'
    })
    const sig = Buffer.from(signature, 'hex')
    // compact 64-byte or DER; Node verify accepts DER. Accept compact by wrapping if needed.
    const der = sig.length === 64 ? compactToDer(sig) : sig
    const verifier = createVerify('sha256')
    verifier.update(Buffer.from(message))
    if (!verifier.verify(key, der)) fail('Invalid signature')
  } catch (error) {
    if (error.statusCode) throw error
    fail('Invalid signature')
  }
  return true
}

function compactToDer (compact) {
  const r = Buffer.from(compact.subarray(0, 32))
  const s = Buffer.from(compact.subarray(32, 64))
  const toInt = (buf) => {
    let i = 0
    while (i < buf.length - 1 && buf[i] === 0) i++
    let v = buf.subarray(i)
    if (v[0] & 0x80) v = Buffer.concat([Buffer.from([0]), v])
    return v
  }
  const rb = toInt(r)
  const sb = toInt(s)
  const body = Buffer.concat([
    Buffer.from([0x02, rb.length]), rb,
    Buffer.from([0x02, sb.length]), sb
  ])
  return Buffer.concat([Buffer.from([0x30, body.length]), body])
}

/** Zcash testnet P2PKH (0x1d25) → tm… */
export function zcashTAddress (h160) {
  const payload = Buffer.concat([Buffer.from([0x1d, 0x25]), Buffer.from(h160)])
  const checksum = createHash('sha256').update(createHash('sha256').update(payload).digest()).digest().subarray(0, 4)
  return b58encode(Buffer.concat([payload, checksum]))
}

function b58encode (data) {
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
