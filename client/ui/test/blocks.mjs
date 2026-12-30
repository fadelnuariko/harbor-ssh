import test from 'node:test'
import assert from 'node:assert/strict'
import { block } from '../src/blocks.ts'
test('a command block runs from its prompt line to the line before the next prompt', () => {
  const starts = [12, 3, 7, 7, -1]
  assert.deepEqual(block(starts, 3, 20), { start: 3, end: 6 })
  assert.deepEqual(block(starts, 6, 20), { start: 3, end: 6 })
  assert.deepEqual(block(starts, 7, 20), { start: 7, end: 11 })
  assert.deepEqual(block(starts, 19, 20), { start: 12, end: 19 })
  assert.deepEqual(block(starts, 20, 20), { start: 12, end: 19 })
})
test('lines above the first entered command belong to no block', () => {
  assert.equal(block([3], 2, 9), undefined)
  assert.equal(block([], 4, 9), undefined)
  assert.equal(block([-1], 4, 9), undefined)
})
test('a command without output is a block of one line', () => {
  assert.deepEqual(block([3, 4], 3, 5), { start: 3, end: 3 })
  assert.deepEqual(block([5], 5, 5), { start: 5, end: 5 })
  assert.deepEqual(block([5, 9], 6, 6), { start: 5, end: 5 })
})
