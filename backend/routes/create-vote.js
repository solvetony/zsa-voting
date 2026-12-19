import { signedEnvelope, identifier, cid, fail } from '../lib/validation.js'

export default async function (app) {
  const { required, storage, save, verifyProof, nullifiers } = app
  app.post('/voting-api/spaces/:space/proposals/:proposal/votes', async request => {
    const space = await required(`spaces/${identifier(request.params.space)}.json`)
    const proposal = await required(`proposals/${space.data.id}/${cid(request.params.proposal)}.json`)
    const envelope = signedEnvelope(request.body, 'vote:create')
    const { data, address } = envelope
    if (data.space !== space.data.id || data.proposalCid !== proposal.cid || data.voterNetwork !== 'zcash' || data.realVoter !== address) fail('Vote does not match this proposal')
    if (!Array.isArray(data.choices) || data.choices.length !== 1 || !Number.isInteger(data.choices[0]) || data.choices[0] < 0 || data.choices[0] >= proposal.data.choices.length) fail('Invalid choice')
    if (data.remark !== undefined && (typeof data.remark !== 'string' || data.remark.length > 1000)) fail('Invalid remark')
    const now = Date.now() / 1000
    if (now < proposal.data.startDate || now >= proposal.data.endDate) fail('Voting is not open', 409)
    const key = `votes/${space.data.id}/${proposal.cid}/${address}.json`
    if (await storage.get(key)) fail('This wallet has already voted', 409)
    const proof = data.proof || request.body?.proof
    if (!proof) fail('Historical balance proof is required')
    const verified = await verifyProof.verify(proof, {
      spaceId: space.data.id,
      proposalId: proposal.cid,
      choice: data.choices[0],
      address,
      assetBase: space.tokenInfo.assetBase
    })
    if (BigInt(verified.weightRaw) === 0n) fail('No token balance at the snapshot height', 403)
    if (verified.nullifiers.length) {
      await nullifiers.reserve(space.data.id, proposal.cid, verified.nullifiers, address)
    }
    if (Date.now() / 1000 >= proposal.data.endDate) fail('Voting has closed', 409)
    return save(key, envelope, {
      weightRaw: verified.weightRaw,
      decimals: space.tokenInfo.decimals ?? 0,
      proofKind: verified.proofKind,
      nullifiers: verified.nullifiers
    })
  })
}
