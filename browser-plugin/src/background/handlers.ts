/**
 * Background request handlers (port of zillions handlers.ts).
 * Adds dapp/proveHistoricalAssetBalance for ZSA voting.
 */

export type ZconnectRequest = {
  method: string
  params?: Record<string, unknown>
}

export type ProveRequest = {
  assetBase: string
  snapshotHeight: number
  snapshotBlockHash?: string
  proposalId: string
  choice: number
  anchorRoot?: string
  genesisHash?: string
}

export type ProveResult = {
  kind: 'claim-v1' | 'zk-v1'
  publicInputs: Record<string, unknown>
  signature: string
  signerPubkey: string
  weightRaw: string
  nullifiers: string[]
}

export async function handleZconnect (
  request: ZconnectRequest,
  deps: {
    getAccounts: () => Promise<string[]>
    signMessage: (message: string) => Promise<{ signature: string, signerPubkey: string }>
    proveHistoricalAssetBalance: (req: ProveRequest) => Promise<ProveResult>
  }
): Promise<unknown> {
  switch (request.method) {
    case 'requestAccounts':
    case 'getAccounts':
      return deps.getAccounts()
    case 'getNetwork':
      return { networkId: 'zsa', lwdUrl: 'https://zsa.methyl.cc' }
    case 'signMessage':
      return deps.signMessage(String(request.params?.message || ''))
    case 'proveHistoricalAssetBalance':
      return deps.proveHistoricalAssetBalance(request.params as unknown as ProveRequest)
    default:
      throw new Error(`Unsupported Zconnect method: ${request.method}`)
  }
}
