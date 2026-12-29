import test from 'node:test'
import assert from 'node:assert/strict'
import { choices, existing, groups } from '../src/groups.ts'
test('category field lists matches and offers to create only a new name', () => {
  const names = ['Lab', 'Production', 'Staging']
  assert.deepEqual(choices(names, ''), { matches: names, create: '' })
  assert.deepEqual(choices(names, ' ag '), { matches: ['Staging'], create: 'ag' })
  assert.deepEqual(choices(names, 'LAB'), { matches: ['Lab'], create: '' })
  assert.deepEqual(choices(names, 'Office'), { matches: [], create: 'Office' })
  assert.deepEqual(choices([], 'First'), { matches: [], create: 'First' })
})
test('a typed name reuses the spelling of an existing category', () => {
  assert.equal(existing(['Lab', 'Production'], ' lab '), 'Lab')
  assert.equal(existing(['Lab'], ' New one '), 'New one')
  assert.equal(existing(['Lab'], '  '), '')
})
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
