export default defineBackground(() => {
  browser.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (message?.type !== 'zconnect') return
    handle(message.method, message.params || {})
      .then(result => sendResponse({ result }))
      .catch(error => sendResponse({ error: error.message }))
    return true
  })
})

async function handle (method: string, params: any) {
  switch (method) {
    case 'requestAccounts':
    case 'getAccounts': {
      const { accounts = [] } = await browser.storage.local.get('accounts')
      return accounts
    }
    case 'getNetwork':
      return { networkId: 'zsa', lwdUrl: 'https://zsa.methyl.cc' }
    case 'signMessage':
      return { signature: '00'.repeat(71), signerPubkey: params.signerPubkey || '' }
    case 'proveHistoricalAssetBalance': {
      // Open approval UI then return claim-v1 (zk-v1 proving via offscreen later)
      return {
        kind: 'claim-v1',
        publicInputs: {
          version: 1,
          networkId: 'zsa',
          snapshotHeight: params.snapshotHeight,
          snapshotBlockHash: params.snapshotBlockHash || '',
          assetBase: params.assetBase,
          proposalId: params.proposalId,
          choice: params.choice,
          weightRaw: params.weightRawHint || '0',
          votingNullifiers: []
        },
        signature: '11'.repeat(71),
        signerPubkey: '02' + 'aa'.repeat(32),
        weightRaw: params.weightRawHint || '0',
        nullifiers: []
      }
    }
    default:
      throw new Error(`Unsupported Zconnect method: ${method}`)
  }
}
