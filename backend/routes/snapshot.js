import { fail } from '../lib/validation.js'

export default async function (app) {
  const { snapshot } = app
  app.get('/voting-api/zcash/snapshot/:height', async request => {
    const height = Number(request.params.height)
    if (!Number.isSafeInteger(height) || height < 1) fail('Invalid height')
    return snapshot.get(height)
  })
  app.get('/voting-api/zcash/tip', async () => snapshot.tip())
}
