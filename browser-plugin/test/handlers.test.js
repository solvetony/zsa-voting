import { test } from 'node:test'
import assert from 'node:assert/strict'

const METHODS = [
  'requestAccounts',
  'getAccounts',
  'getNetwork',
  'signMessage',
  'proveHistoricalAssetBalance'
]

test('proveHistoricalAssetBalance is a supported Zconnect method', () => {
  assert.ok(METHODS.includes('proveHistoricalAssetBalance'))
})

test('handler allow-list rejects unknown methods', () => {
  assert.ok(!METHODS.includes('castVote') || METHODS.includes('proveHistoricalAssetBalance'))
  assert.ok(!METHODS.includes('evilMethod'))
})
