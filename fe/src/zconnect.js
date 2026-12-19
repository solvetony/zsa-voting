/**
 * Zconnect-style wallet bridge.
 * Works with browser-plugin (window.zconnect) or a local mock for FE tests.
 */

const mock = {
  ready: true,
  accounts: [],
  async requestAccounts () {
    if (!this.accounts.length) this.accounts = ['uregtest1demoalice0000000000000000000000000000000000000000000000000000000']
    return this.accounts
  },
  async signMessage (message) {
    // Local mock signature — real plugin signs with secp256k1.
    return { signature: '0'.repeat(128), signerPubkey: '02' + '11'.repeat(32) }
  },
  async proveHistoricalAssetBalance (req) {
    const weightRaw = req.weightRawHint || '50000'
    return {
      kind: 'claim-v1',
      publicInputs: {
        version: 1,
        networkId: req.networkId || 'zsa',
        genesisHash: req.genesisHash || '',
        snapshotHeight: req.snapshotHeight,
        snapshotBlockHash: req.snapshotBlockHash || '',
        anchorRoot: req.anchorRoot || '',
        assetBase: req.assetBase,
        proposalId: req.proposalId,
        choice: req.choice,
        weightRaw,
        votingNullifiers: req.votingNullifiers || []
      },
      signature: '0'.repeat(128),
      signerPubkey: '02' + '11'.repeat(32),
      weightRaw,
      nullifiers: req.votingNullifiers || []
    }
  }
}

export function getZconnect () {
  if (typeof window !== 'undefined' && window.zconnect) return window.zconnect
  return mock
}

export async function proveHistoricalAssetBalance (req) {
  return getZconnect().proveHistoricalAssetBalance(req)
}
