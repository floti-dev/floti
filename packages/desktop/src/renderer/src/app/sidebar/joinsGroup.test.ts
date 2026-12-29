import { expect, it } from 'vitest'
import { canJoinGroup, type RowDragged } from './joinsGroup'

const row: RowDragged = { host: 'local', kind: 'agent', record: { thread: 't1', parentId: null } }
const group = { host: 'local', away: false }

it('has a session dropped on a group of its computer', () => {
  expect(canJoinGroup(row, group, false)).toBe(true)
})

it.each<[string, Partial<RowDragged>, object, boolean]>([
  ['one that has it', {}, {}, true],
  ['one of another computer', { host: 'box' }, {}, false],
  ['one whose computer is away', {}, { away: true }, false],
  ['what was open before there were groups', {}, { loose: true }, false],
  ['any, for a child', { record: { thread: 't1', parentId: 7 } }, {}, false],
  ['any, for a session its host cannot name', { record: { parentId: null } }, {}, false],
  ['any, for a terminal', { kind: 'terminal' }, {}, false],
  ['any, for a panel', { kind: 'panel', record: undefined }, {}, false]
])('takes no drop on %s', (_, dragged, over, isIn) => {
  expect(canJoinGroup({ ...row, ...dragged }, { ...group, ...over }, isIn)).toBe(false)
})
