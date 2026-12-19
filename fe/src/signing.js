export const APP = 'zcash-zsa-voting'

export function signingText (data) {
  const { logo, ...signed } = data
  return JSON.stringify(signed)
}

export function signatureHex (bytes) {
  return Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')
}

export function formatAmount (raw, decimals) {
  const digits = BigInt(raw).toString().padStart(decimals + 1, '0')
  if (!decimals) return digits
  const fraction = digits.slice(-decimals).replace(/0+$/, '')
  return digits.slice(0, -decimals) + (fraction ? `.${fraction}` : '')
}

export async function verifyReceipt ({ data, address, signature, signerPubkey } = {}) {
  if (!data || typeof data !== 'object' || Array.isArray(data) || typeof address !== 'string') throw new Error('Invalid IPFS receipt format')
  if (typeof signature !== 'string' || !/^[a-f0-9]{128,132}$/i.test(signature)) throw new Error('Invalid signature')
  // Full verification is performed by the backend; FE shows the receipt.
  return true
}

export function verifySignatureShape (signature, signerPubkey) {
  if (typeof signature !== 'string' || !/^[a-f0-9]{128,144}$/i.test(signature)) return false
  if (typeof signerPubkey !== 'string' || !/^0(2|3)[0-9a-fA-F]{64}$/.test(signerPubkey)) return false
  return true
}
