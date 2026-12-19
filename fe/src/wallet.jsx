import { createContext } from 'preact'
import { useContext, useState } from 'preact/hooks'
import { APP, signingText, signatureHex } from './signing.js'
import { getZconnect } from './zconnect.js'

const WalletContext = createContext({ ready: false, wallets: [], address: '', login () {}, logout () {} })
export const useWallet = () => useContext(WalletContext)

function WalletBridge ({ children }) {
  const zc = getZconnect()
  const [address, setAddress] = useState('')
  const [error, setError] = useState('')
  const ready = true

  async function login () {
    setError('')
    try {
      const accounts = await zc.requestAccounts()
      setAddress(accounts[0] || '')
    } catch (e) { setError(e.message || 'Connect failed') }
  }

  async function logout () {
    setError('')
    setAddress('')
  }

  async function sign (value) {
    if (!address) throw new Error('Connect your Zcash wallet first')
    const data = { ...value, app: APP, timestamp: Math.floor(Date.now() / 1000) }
    const signed = await zc.signMessage(signingText(data))
    return {
      data,
      address,
      signature: typeof signed.signature === 'string' ? signed.signature : signatureHex(signed.signature),
      signerPubkey: signed.signerPubkey
    }
  }

  async function prove (req) {
    return zc.proveHistoricalAssetBalance({ ...req, address })
  }

  return (
    <WalletContext.Provider value={{ ready, authenticated: Boolean(address), wallets: address ? [{ address }] : [], address, error, login, logout, sign, prove }}>
      {children}
    </WalletContext.Provider>
  )
}

export default function WalletProvider ({ children }) {
  return <WalletBridge>{children}</WalletBridge>
}

export function DisconnectedProvider ({ children }) {
  return <WalletContext.Provider value={{ ready: false, wallets: [], address: '', login () {}, logout () {} }}>{children}</WalletContext.Provider>
}
