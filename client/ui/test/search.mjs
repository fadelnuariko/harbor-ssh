import test from 'node:test'
import assert from 'node:assert/strict'
import { fuzzy } from '../src/fuzzy.ts'
test('matches ordered letters ignoring case', () => {
  assert.ok(fuzzy('PrD', 'Production'))
  assert.ok(!fuzzy('dpr', 'Production'))
})
test('ignores surrounding whitespace and matches empty queries', () => {
  assert.ok(fuzzy('   ', 'local'))
  assert.ok(fuzzy(' db ', 'database'))
  assert.ok(!fuzzy('bb', 'database'))
})
