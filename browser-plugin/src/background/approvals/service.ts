export type ApprovalRequest = {
  kind: 'proveAssetBalance' | 'signMessage'
  origin: string
  summary: string
  payload: unknown
}

export type ApprovalDecision = { approved: boolean, note?: string }

/**
 * User approval for proveHistoricalAssetBalance / signMessage.
 * UI lives in approvals/screens/.
 */
export class ApprovalService {
  private queue: ApprovalRequest[] = []
  private resolvers = new Map<string, (d: ApprovalDecision) => void>()

  async request (req: ApprovalRequest): Promise<ApprovalDecision> {
    const id = crypto.randomUUID()
    this.queue.push({ ...req, payload: { id, ...((req.payload as object) || {}) } })
    return new Promise((resolve) => {
      this.resolvers.set(id, resolve)
    })
  }

  resolve (id: string, decision: ApprovalDecision) {
    this.resolvers.get(id)?.(decision)
    this.resolvers.delete(id)
    this.queue = this.queue.filter(r => (r.payload as { id?: string })?.id !== id)
  }

  pending () {
    return this.queue
  }
}
