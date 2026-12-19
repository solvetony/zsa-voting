// Zconnect provider in page context.
const CHANNEL = 'zconnect-zsa-voting'
const pending = new Map()
let nextId = 1

window.addEventListener('message', (event) => {
  if (event.source !== window) return
  const msg = event.data
  if (!msg || msg.channel !== CHANNEL || msg.direction !== 'to-page') return
  const entry = pending.get(msg.id)
  if (!entry) return
  pending.delete(msg.id)
  if (msg.error) entry.reject(new Error(msg.error))
  else entry.resolve(msg.result)
})

function call (method: string, params: unknown = {}) {
  const id = nextId++
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    window.postMessage({ channel: CHANNEL, direction: 'to-extension', id, method, params }, '*')
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id)
        reject(new Error('Zconnect request timed out'))
      }
    }, 120000)
  })
}

;(window as any).zconnect = {
  isZconnect: true,
  requestAccounts: () => call('requestAccounts'),
  getAccounts: () => call('getAccounts'),
  getNetwork: () => call('getNetwork'),
  signMessage: (message: string) => call('signMessage', { message }),
  proveHistoricalAssetBalance: (req: unknown) => call('proveHistoricalAssetBalance', req)
}
window.dispatchEvent(new Event('zconnect#initialized'))
