import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { join, dirname } from 'node:path'

const bin = process.env.ZSA_ZK_VERIFY_BIN ||
  join(dirname(fileURLToPath(import.meta.url)), '../../libs/zk-v1/target/release/zsa-zk-verify')

function verify (input) {
  return new Promise((resolve, reject) => {
    const child = spawn(bin, [], { stdio: ['pipe', 'pipe', 'pipe'] })
    let out = ''
    let err = ''
    child.stdout.on('data', d => { out += d })
    child.stderr.on('data', d => { err += d })
    child.on('error', reject)
    child.on('close', code => {
      if (code !== 0) return reject(new Error(err || `exit ${code}`))
      try { resolve(JSON.parse(out)) } catch (e) { reject(e) }
    })
    child.stdin.write(input)
    child.stdin.end()
    setTimeout(() => child.kill('SIGTERM'), 15000)
  })
}

test('zk-v1 verifier rejects empty proof', async () => {
  const input = JSON.stringify({
    proof: '00',
    publicInputs: {
      weightRaw: '60',
      snapshotRoot: '00'.repeat(32),
      contextHash: '07'.repeat(32)
    }
  })
  const result = await verify(input)
  assert.equal(result.valid, false)
  assert.equal(result.proofKind, 'zk-v1')
})

test('zk-v1 verifier binary exists', async () => {
  assert.ok(bin)
  const result = await verify('{"proof":"00","publicInputs":{"weightRaw":"0","snapshotRoot":"00","contextHash":"00"}}')
  assert.equal(result.valid, false)
})
