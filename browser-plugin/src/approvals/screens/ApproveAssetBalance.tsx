/**
 * Approval UI for historical ZSA balance proof (Zconnect proveHistoricalAssetBalance).
 * Port of zillions ApproveVote.tsx adapted for asset snapshots.
 */
export type ApproveAssetBalanceProps = {
  origin: string
  assetBase: string
  snapshotHeight: number
  snapshotBlockHash?: string
  proposalId: string
  choice: number
  weightRaw?: string
  nullifierCount?: number
  onApprove: () => void
  onReject: () => void
}

export default function ApproveAssetBalance (props: ApproveAssetBalanceProps) {
  return (
    <div className='approve-balance'>
      <h2>Prove historical ZSA balance</h2>
      <p>Origin: <code>{props.origin}</code></p>
      <dl>
        <dt>Asset</dt>
        <dd><code>{props.assetBase}</code></dd>
        <dt>Snapshot height</dt>
        <dd>#{props.snapshotHeight}</dd>
        <dt>Block hash</dt>
        <dd><code>{props.snapshotBlockHash || '—'}</code></dd>
        <dt>Proposal</dt>
        <dd><code>{props.proposalId}</code></dd>
        <dt>Choice</dt>
        <dd>{props.choice}</dd>
        {props.weightRaw != null && (<><dt>Weight</dt><dd>{props.weightRaw}</dd></>)}
        {props.nullifierCount != null && (<><dt>Nullifiers</dt><dd>{props.nullifierCount}</dd></>)}
      </dl>
      <p className='notice'>Your note openings stay in the wallet. Only a proof and weight leave the extension.</p>
      <div className='actions'>
        <button type='button' className='secondary' onClick={props.onReject}>Reject</button>
        <button type='button' className='primary' onClick={props.onApprove}>Approve proof</button>
      </div>
    </div>
  )
}
