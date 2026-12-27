import { expect, it } from 'vitest'
import {
  arrangementOf,
  closePanel,
  EMPTY_ARRANGEMENT,
  marksOf,
  openPanel,
  paneId,
  panelsOf,
  sessionRef,
  type Arrangement,
  type SessionRecord
} from '@floti/core/types'
import type { KeptPanel, PanelShows } from '../../../../shared/host/protocol'
import { panelsHere, rootOfFile, showsOf, type HostFacts } from './listed'
import { NO_MEMORY, removalRefused, syncGroup, type GroupMemory } from './sync'

const row = (id: number, thread: string, more: Partial<SessionRecord> = {}): SessionRecord => ({ id, thread, ...more }) as SessionRecord
const facts = (sessions = [row(1, 'a'), row(2, 'b'), row(3, 'c', { parentId: 1 })]): HostFacts => ({
  host: 'local',
  sessions,
  terminals: [{ id: 7, startedAtMs: 70, folder: '/work' } as HostFacts['terminals'][number]],
  rootOf: () => '/work',
  awaited: [],
  terminalId: () => 40
})
const kept = (id: number, shows: PanelShows, more: Partial<KeptPanel> = {}): KeptPanel => ({ id, shows, maker: null, kept: true, openedAt: '', session: null, ...more })
const A = kept(1, { kind: 'session', session: 'a' })
const B = kept(2, { kind: 'session', session: 'b' })
const NOTES = kept(3, { kind: 'file', path: '/work/notes.md' }, { maker: 'a', kept: false })
const ids = (arrangement: Arrangement): string[] => panelsOf(arrangement).map(paneId)

const sync = (arrangement: Arrangement, listed: KeptPanel[], memory: GroupMemory = NO_MEMORY, now = facts()) =>
  syncGroup(arrangement, panelsHere(listed, now), memory, now)

/** The group with these panels, as it is once they are drawn. */
const drawn = (listed: KeptPanel[]) => sync(sync(EMPTY_ARRANGEMENT, listed).arrangement, listed)

it('opens what another device put in the group, in its reused spot when it is not kept', () => {
  const { arrangement, asks } = sync(EMPTY_ARRANGEMENT, [A, B, NOTES])
  expect(ids(arrangement).sort()).toEqual(['file:/work/notes.md', 'session:1', 'session:2'])
  expect(marksOf(arrangement, 'file:/work/notes.md')).toMatchObject({ spot: true, maker: sessionRef(1) })
  expect(asks).toEqual([])
})

it('asks the host once for what was opened here, and not for a child', () => {
  const opened = openPanel(openPanel(arrangementOf(sessionRef(1)), sessionRef(2)), sessionRef(3), { maker: sessionRef(1) })
  const first = sync(opened, [A])
  expect(first.asks).toEqual([{ ask: 'add', shows: { kind: 'session', session: 'b' }, maker: null, kept: true }])
  expect(sync(first.arrangement, [A], first.memory).asks).toEqual([])
  const answered = sync(first.arrangement, [A, B], first.memory)
  expect(answered.asks).toEqual([])
  expect(ids(answered.arrangement)).toEqual(ids(opened))
})

it('takes away on the host what was closed here, and does not open it again meanwhile', () => {
  const before = drawn([A, B])
  const closed = sync(closePanel(before.arrangement, 'session:2'), [A, B], before.memory)
  expect(closed.asks).toEqual([{ ask: 'remove', panel: 2 }])
  const waiting = sync(closed.arrangement, [A, B], closed.memory)
  expect(waiting.asks).toEqual([])
  expect(ids(waiting.arrangement)).toEqual(['session:1'])
  // Refused, it is there after all.
  expect(ids(sync(waiting.arrangement, [A, B], removalRefused(waiting.memory, 2)).arrangement)).toEqual(['session:1', 'session:2'])
})

it('does not take a panel on its way in for one that was closed', () => {
  const first = sync(EMPTY_ARRANGEMENT, [A, B])
  const again = sync(EMPTY_ARRANGEMENT, [A, B], first.memory)
  expect(again.asks).toEqual([])
  expect(ids(again.arrangement)).toHaveLength(2)
})

it('closes here what another device closed', () => {
  const before = drawn([A, B])
  const after = sync(before.arrangement, [A], before.memory)
  expect(ids(after.arrangement)).toEqual(['session:1'])
  expect(after.asks).toEqual([])
})

it('keeps a session in the group when it goes on in another row, or its host does not list it', () => {
  const before = drawn([A, B])
  const gone = facts([row(1, 'a')])
  expect(sync(closePanel(before.arrangement, 'session:2'), [A, B], before.memory, gone).asks).toEqual([])
  const resumed = facts([row(1, 'a'), row(2, 'b'), row(9, 'b')])
  const after = sync(closePanel(before.arrangement, 'session:2'), [A, B], before.memory, resumed)
  expect(after.asks).toEqual([])
  expect(ids(after.arrangement)).toEqual(['session:1', 'session:9'])
})

it('puts a session that went on in another row where it stood', () => {
  const before = drawn([A, B])
  const after = sync(before.arrangement, [A, B], before.memory, facts([row(1, 'a'), row(2, 'b'), row(9, 'a')]))
  expect(ids(before.arrangement)).toEqual(['session:1', 'session:2'])
  expect(ids(after.arrangement)).toEqual(['session:9', 'session:2'])
  expect(after.asks).toEqual([])
})

it('keeps on the host what was kept here', () => {
  const before = drawn([A, NOTES])
  const { arrangement } = before
  const id = 'file:/work/notes.md'
  const keptHere = { ...arrangement, marks: { ...arrangement.marks, [id]: { ...marksOf(arrangement, id), spot: false } } }
  expect(sync(keptHere, [A, NOTES], before.memory).asks).toEqual([{ ask: 'keep', panel: 3 }])
})

it('names a terminal by its start, and tells the host nothing of a web page or another computer’s session', () => {
  expect(panelsHere([kept(4, { kind: 'terminal', id: 7, startedAtMs: 70 }), kept(5, { kind: 'terminal', id: 7, startedAtMs: 1 })], facts())).toMatchObject([
    { panel: 4, ref: { kind: 'terminal', id: 40, path: '/work', pterm: 7, startedAtMs: 70 } }
  ])
  expect(showsOf({ kind: 'browser', page: 1 }, facts())).toBeNull()
  expect(showsOf(sessionRef(1, 'box'), facts())).toBeNull()
})

it('finds the innermost project of a file', () => {
  const projects = ['C:\\work', 'C:\\work\\app', 'C:\\work\\application']
  expect(rootOfFile('C:\\work\\app\\src\\a.ts', projects)).toBe('C:\\work\\app')
  expect(rootOfFile('D:\\x\\a.ts', projects)).toBe('D:\\x')
})
