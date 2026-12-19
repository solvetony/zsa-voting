import { signedEnvelope, identifier, text, publicKey, assetBase, fail } from '../lib/validation.js'

export default async function (app) {
  const { storage, save } = app
  app.post('/voting-api/spaces', async request => {
    const envelope = signedEnvelope(request.body, 'space:create')
    const { data } = envelope
    identifier(data.id)
    text(data.name, 'space name', 100)
    text(data.description, 'description', 2000)
    publicKey(data.token)
    const base = assetBase(data.assetBase)
    const expectedNetwork = {
      networks: [{
        network: 'zcash',
        assets: [{ type: 'zsa', contract: data.token, assetBase: base }]
      }]
    }
    if (JSON.stringify(data.networksConfig) !== JSON.stringify(expectedNetwork)) fail('Token configuration does not match this space')
    if (await storage.get(`spaces/${data.id}.json`)) fail('Space ID already exists', 409)
    return save(`spaces/${data.id}.json`, envelope, {
      tokenInfo: {
        assetBase: base,
        symbol: data.symbol || '',
        decimals: data.decimals ?? 0,
        networkId: 'zsa'
      }
    })
  })
}
