import test from 'node:test'
import assert from 'node:assert/strict'
import { groups } from '../src/groups.ts'
const host = (id, label) => ({ id, label })
test('one unnamed group when nothing is categorized', () => {
  const out = groups([host('b', 'beta'), host('a', 'Alpha')], {})
  assert.deepEqual(out.map(g => [g.name, g.items.map(h => h.id)]), [['', ['a', 'b']]])
  assert.deepEqual(groups([], { a: 'Prod' }), [])
})
test('named categories sorted ignoring case, uncategorized last', () => {
  const items = [host('1', 'web 10'), host('2', 'web 2'), host('3', 'db'), host('4', 'loose'), host('5', 'cache')]
  const out = groups(items, { 1: 'prod', 2: 'Prod', 3: 'Lab', 5: '  ', 9: 'Unused' })
  assert.deepEqual(out.map(g => [g.name, g.items.map(h => h.id)]), [['Lab', ['3']], ['prod', ['2', '1']], ['', ['5', '4']]])
})
test('hosts with equal labels keep their given order', () => {
  const out = groups([host('mine', 'Web'), host('shared', 'web')], {})
  assert.deepEqual(out[0].items.map(h => h.id), ['mine', 'shared'])
})
