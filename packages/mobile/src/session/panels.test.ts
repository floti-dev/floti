import { expect, it } from 'vitest'
import type { KeptPanel, PluginInfo, PluginLink } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { KeptArtifact } from '../artifacts/artifacts'
import type { HostSession } from '../runtime/types'
import type { Task } from './agents'
import { groupPanels, type Has, hasStrip, isBorrowed, nameOf, pageAfter, type Panel, pagesOnPhone, panelsOf, placeOf, sessionKey, stripRows, stripSays } from './panels'

const session = (id: number, parentId: number | null = null, more: Partial<HostSession> = {}): HostSession => ({
  id,
  name: `agent-${id}`,
  title: null,
  backend: 'claude-code',
  folder: '/work',
  branch: null,
  parentId,
  parentName: null,
  outlives: false,
  command: null,
  state: 'working',
  since: null,
  detail: null,
  ...more
})
const artifact = (id: string, by: number | null, more: Partial<KeptArtifact> = {}): KeptArtifact => ({
  id,
  title: `page ${id}`,
  summary: '',
  kind: 'html',
  version: 1,
  session: by,
  sessionTitle: null,
  backend: 'claude-code',
  createdAt: '2026-12-01T10:00:00Z',
  updatedAt: '2026-12-01T10:00:00Z',
  picture: false,
  ...more
})
const HAS: Has = { list: [], known: [], artifacts: [], kept: { owners: new Map(), groups: null }, terminals: [], linkTo: () => null }
const of = (list: readonly HostSession[], anchor: number, artifacts: readonly KeptArtifact[] = [], known = list) =>
  panelsOf({ ...HAS, list, known, artifacts }, anchor)
const keys = (panels: readonly Panel[]) => panels.map(({ key }) => key)

const command = { command: 'pnpm dev', name: 'pnpm dev', state: 'unknown' } as const
/** 1 started 2, a command 3 and 4; 2 started 5. 6 stands by itself. */
const LIST = [session(1), session(2, 1), session(5, 2), session(3, 1, command), session(4, 1), session(6)]

it('has the session, its child sessions, their commands, then what they made, whoever of them is open', () => {
  const artifacts = [artifact('late', 1, { createdAt: '2026-12-02T10:00:00Z' }), artifact('early', 5), artifact('other', 6)]
  const expected = ['session 1', 'session 2', 'session 5', 'session 4', 'session 3', 'artifact early', 'artifact late']
  for (const anchor of [1, 2, 3, 4, 5]) expect(keys(of(LIST, anchor, artifacts))).toEqual(expected)
  expect(of(LIST, 1, artifacts).map(({ depth }) => depth)).toEqual([0, 1, 2, 1, 1, 1, 1])
  expect(keys(of(LIST, 6, artifacts))).toEqual(['session 6', 'artifact other'])
})

it('a child’s own command stays with it', () => {
  const list = [session(1), session(2, 1), session(3, 2, command), session(4, 1), session(5, 1, command)]
  expect(keys(of(list, 1))).toEqual(['session 1', 'session 2', 'session 3', 'session 4', 'session 5'])
})

it('an artifact stays with the session that goes on with its work', () => {
  const goesOn = [session(9, null, { thread: 't' })]
  expect(keys(of(goesOn, 9, [artifact('a', 1, { thread: 't' }), artifact('b', 1, { thread: 'u' })]))).toEqual(['session 9', 'artifact a'])
})

it('one that has ended keeps its page where it stood while it is the one open', () => {
  const without = LIST.filter(({ id }) => id !== 2 && id !== 5)
  expect(keys(of(without, 2, [], LIST))).toEqual(['session 1', 'session 2', 'session 4', 'session 3'])
  expect(keys(of(without, 1, [], LIST))).toEqual(['session 1', 'session 4', 'session 3'])
  expect(keys(of([], 1, [], LIST))).toEqual(['session 1'])
})

it('one the phone has never seen has a page and what it made', () => {
  const panels = of(LIST, 8, [artifact('a', 8)])
  expect(keys(panels)).toEqual(['session 8', 'artifact a'])
  expect(panels.map(nameOf)).toEqual(['Session', 'page a'])
})

it('says what a page is and whose', () => {
  const panels = of([session(1, null, { ownTitle: 'Clip editor' }), session(2, 1), session(3, 1, command)], 1, [artifact('a', 2)])
  expect(panels.map(placeOf)).toEqual([null, ['Clip editor', 'Child session'], ['Clip editor', 'Command'], ['agent-2', 'Artifact']])
  expect(panels.map(nameOf)).toEqual(['Clip editor', 'agent-2', 'pnpm dev', 'page a'])
})

const lines = (panels: readonly Panel[], on: number, live = true) =>
  stripRows(panels, sessionKey(on), live).map((row) => (row.kind === 'panel' ? row.panel.key : row.panels.map(({ id }) => id)))

it('folds the children that are done after those that are not, once there are two and never the one on show', () => {
  const idle = { state: 'idle' } as const
  const panels = of([session(1, null, idle), session(2, 1, idle), session(3, 1, command), session(4, 1), session(5, 1, idle)], 1)
  expect(lines(panels, 1)).toEqual(['session 1', 'session 4', [2, 5], 'session 3'])
  expect(lines(panels, 2)).toEqual(['session 1', 'session 2', 'session 4', 'session 5', 'session 3'])
  // What they do is not known while the host is away.
  expect(lines(panels, 1, false)).toEqual(['session 1', 'session 2', 'session 4', 'session 5', 'session 3'])
})

const task = (id: string, kind: Task['kind']): Task => ({ id, kind, name: `the ${id}`, isCommandLine: false, since: 0, output: null, backend: 'claude-code' })

it('says which is on show, who works, and who needs the user, the longest waiting first', () => {
  const waiting = { state: 'waiting' } as const
  const panels = of(
    [session(1), session(2, 1, { ...waiting, since: 500 }), session(3, 1, { ...waiting, since: 100 }), session(4, 1, { state: 'error' })],
    1
  )
  const tasks = [task('look', 'agent'), task('build', 'command')]
  expect(stripSays(panels, sessionKey(1), tasks, true)).toEqual({
    at: 1,
    of: 4,
    working: ['agent-1', 'the look'],
    asking: ['agent-3', 'agent-2'],
    failed: ['agent-4'],
    commands: 1
  })
  expect(stripSays(panels, sessionKey(3), [], true)).toMatchObject({ at: 3, asking: ['agent-2'] })
  expect(stripSays(panels, sessionKey(1), tasks, false)).toMatchObject({ at: 1, of: 4, working: [], asking: [], failed: [] })
})

const keep = (id: number, shows: KeptPanel['shows'], more: Partial<KeptPanel> = {}): KeptPanel => ({
  id,
  shows,
  maker: null,
  kept: false,
  openedAt: '2026-12-01T10:00:00Z',
  session: null,
  ...more
})
const file = (path: string, maker: string | null = null) => keep(1, { kind: 'file', path }, { maker })
const put = (thread: string, was: number) =>
  keep(2, { kind: 'session', session: thread }, { session: { id: was, name: `was-${was}`, conversationId: 'c', backend: 'codex' } })
const has = (list: readonly HostSession[], owners: Record<string, readonly KeptPanel[]>, more: Partial<Has> = {}): Has => ({
  ...HAS,
  list,
  known: list,
  kept: { owners: new Map(Object.entries(owners)), groups: null },
  ...more
})
const T1 = session(1, null, { thread: 'a' })
const T2 = session(2, 1, { thread: 'b' })
const T6 = session(6, null, { thread: 'f' })

it('what was opened beside a session stands between its commands and its artifacts, each thing once', () => {
  const panels = panelsOf(
    has(
      [T1, T2, session(3, 1, command), T6],
      {
        'session a': [
          file('/work/a.ts', 'b'),
          keep(3, { kind: 'terminal', id: 4, startedAtMs: 9 }),
          put('f', 6),
          put('gone', 7),
          keep(5, { kind: 'page', address: 'http://localhost:80/' }),
          keep(6, { kind: 'page', address: 'http://localhost:5173/' })
        ],
        'session b': [file('/work/a.ts')],
        'session f': [file('/work/other.ts')]
      },
      { artifacts: [artifact('x', 1)], linkTo: (address) => (address.includes('5173') ? 'https://shared' : null) }
    ),
    2
  )
  expect(keys(panels)).toEqual([
    'session 1',
    'session 2',
    'session 3',
    'file /work/a.ts',
    'terminal 4 9',
    'session 6',
    'session 7',
    'page http://localhost:5173/',
    'artifact x'
  ])
  expect(panels.slice(3).map(nameOf)).toEqual(['a.ts', 'Terminal', 'agent-6', 'was-7', 'localhost:5173', 'page x'])
  expect(placeOf(panels[3] as Panel)).toEqual(['agent-2', 'File'])
  // Going to these two leaves the pages those of session 1.
  expect(keys(panels.filter((panel) => panel.kind === 'session' && isBorrowed(panel)))).toEqual(['session 6', 'session 7'])
})

it('a group has each of its sessions with its own pages, and what was opened in it with the session it was opened by', () => {
  const owners = {
    'group g': [put('a', 1), file('/work/loose.ts'), put('b', 2), put('gone', 7), put('f', 6), file('/work/by-f.ts', 'f')],
    'session a': [file('/work/a.ts')]
  }
  const list = [T1, T2, T6, session(8)]
  const panels = groupPanels(has(list, owners), 'g', null)
  expect(keys(panels)).toEqual(['session 1', 'session 2', 'file /work/a.ts', 'session 7', 'session 6', 'file /work/by-f.ts', 'file /work/loose.ts'])
  expect(panels.map(({ top }) => top)).toEqual(['session 1', 'session 1', 'session 1', 'session 7', 'session 6', 'session 6', null])
  expect(stripRows(panels, 'session 1', true).filter(({ divides }) => divides).map(({ key }) => key)).toEqual(['session 7', 'session 6', 'file /work/loose.ts'])
  expect(panels.some((panel) => panel.kind === 'session' && isBorrowed(panel))).toBe(false)
  // Done with one, its own pages are passed over too.
  expect(pageAfter(panels, 'session 1')).toBe('session 7')
  expect(pageAfter(panels, 'session 7')).toBe('session 6')
  expect(pageAfter(panels.slice(0, 4), 'session 7')).toBe('file /work/a.ts')
  expect(pageAfter(panels.slice(0, 3), 'session 1')).toBeNull()
  // The one open keeps its page once it has ended.
  expect(keys(groupPanels({ ...has([T1, T6], owners), known: list }, 'g', 2)).slice(0, 2)).toEqual(['session 1', 'session 2'])
  expect(groupPanels(has(list, owners), 'none', null)).toEqual([])
  // One of them that is put beside another too keeps its own place and pages.
  const both = { ...owners, 'session a': [put('f', 6)], 'session f': [file('/work/of-f.ts')] }
  expect(keys(groupPanels(has(list, both), 'g', null))).toEqual(['session 1', 'session 2', 'session 7', 'session 6', 'file /work/of-f.ts', 'file /work/by-f.ts', 'file /work/loose.ts'])
})

it('has a strip for a session by itself once it changed a file', () => {
  const panels = of([session(1)], 1)
  expect(hasStrip(panels, [])).toBe(false)
  const changed = { files: [], whole: true, unread: 0 }
  expect(hasStrip(panels, [], changed)).toBe(false)
  expect(hasStrip(panels, [], { ...changed, unread: 1 })).toBe(true)
  const file = { path: '/work/a.ts', name: 'a.ts', added: 1, removed: 0, deleted: false, at: 1 }
  expect(hasStrip(panels, [], { ...changed, files: [file] })).toBe(true)
})

it('has a line for each plugin page that works on a phone, and a strip for one', () => {
  const link = (plugin: string, tab: string): PluginLink => ({ id: `${plugin}/${tab}`, plugin, tab, params: {}, title: tab, at: 1 })
  const plugin = (id: string, enabled: boolean) =>
    ({ id, enabled, icon: 'icon', tabs: { item: { title: 'Item', mobile: true }, wide: { title: 'Wide', mobile: false } } }) as unknown as PluginInfo
  const links = [link('sample', 'item'), link('sample', 'wide'), link('sample', 'gone'), link('off', 'item'), link('unknown', 'item')]
  const linked = pagesOnPhone(links, [plugin('sample', true), plugin('off', false)])
  expect(linked).toEqual([{ link: links[0], icon: 'icon' }])
  expect(hasStrip(of([session(1)], 1), [], null, linked)).toBe(true)
})
