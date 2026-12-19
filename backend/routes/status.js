export default async function (app) {
  const { storage, snapshot } = app
  app.get('/voting-api/status', async () => ({
    storageReady: storage.ready,
    networkId: snapshot.networkId,
    lwdUrl: snapshot.lwdUrl,
    genesisHash: snapshot.genesisHash
  }))
}
