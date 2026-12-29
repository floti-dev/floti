import { expect, it } from 'vitest'
import { arrangementOf, EMPTY_ARRANGEMENT, placePanel, sessionFamilies, type PanelRef, type LiveSession, type SessionPrompt, type SessionRecord } from '@floti/core/types'
import type { CapsuleRequest } from '@floti/ui'
import type { SessionNow } from '../panels/sessionSubject'
import type { PanelFacts } from '../panels/panelSubject'
import { besidePanels, inNoGroup, overRequests, sidebarGroups, sidebarSessions, type HostSessions, type SidebarFacts } from './sessionRows'

const record = (id: number, more: Partial<SessionRecord> = {}): SessionRecord =>
  ({
    id,
    name: `s${String(id)}`,
    status: 'running',
    backend: 'codex',
    cwd: 'C:\\work\\cove-web',
    projectPath: null,
    startedAt: `2026-12-27T00:00:0${String(id)}Z`,
    ...more
  }) as SessionRecord

const PROMPT = { id: 'p1' } as SessionPrompt
const REQUEST: CapsuleRequest = { text: 'pnpm test', isCommand: true, answers: ['allowOnce', 'deny'], answered: false, problem: null }

const host = (sessions: SessionRecord[], more: Partial<HostSessions> = {}): HostSessions => ({
  host: 'local',
  computer: null,
  away: false,
  families: sessionFamilies(sessions, new Set(sessions.map(({ id }) => id))),
  terminals: [],
  loose: [],
  outside: [],
  ...more
})

const facts = (states: Record<number, Partial<SessionNow>> = {}): SidebarFacts => ({
  now: 0,
  nowOf: (_, { id }) => ({ state: 'idle', since: null, message: null, ...states[id] }),
  statusOf: () => null,
  projectOf: (_, path) => path.split('\\').at(-1)!,
  subjectOf: () => null,
  shownOf: () => null,
  besideOf: () => [],
  terminalsAsking: () => [],
  requestOf: () => REQUEST,
  noticeOf: () => undefined,
  publicOf: () => []
})

const names = (hosts: HostSessions[], states?: Record<number, Partial<SessionNow>>): string[] =>
  sidebarSessions(hosts, facts(states)).map(({ name }) => name)

it('puts what needs the user first, and the newest before the others whatever they do', () => {
  const sessions = [record(1), record(2), record(3)]
  expect(names([host(sessions)])).toEqual(['s3', 's2', 's1'])
  expect(names([host(sessions)], { 1: { state: 'busy' } })).toEqual(['s3', 's2', 's1'])
  expect(names([host(sessions)], { 1: { state: 'waiting' } })).toEqual(['s1', 's3', 's2'])
})

it('has a child under its parent only while it asks', () => {
  const sessions = [record(1), record(2, { parentId: 1 }), record(3, { parentId: 2 })]
  const rows = (states: Record<number, Partial<SessionNow>>) => sidebarSessions([host(sessions)], facts(states))
  expect(rows({ 2: { state: 'busy' } })).toMatchObject([{ name: 's1', asks: [] }])
  expect(rows({ 3: { state: 'waiting', prompt: PROMPT } })).toMatchObject([{ name: 's1', asks: [{ id: 'session:3', child: 's3', request: REQUEST }] }])
})

it('says that an artifact of a session, or of a child of it, is public', () => {
  const sessions = [record(1), record(2, { parentId: 1 }), record(3)]
  const rows = sidebarSessions([host(sessions)], { ...facts(), publicOf: (_, { id }) => (id === 2 ? ['Costs'] : []) })
  expect(rows.map(({ name, isPublic, hint }) => [name, isPublic, hint])).toEqual([
    ['s3', undefined, 'C:\\work\\cove-web'],
    ['s1', true, 'C:\\work\\cove-web\nPublic: Costs']
  ])
})

it('names what is open beside a session as its panels do, a page with no title without what its address may keep secret', () => {
  const known = {
    projectOf: () => 'cove-web',
    projectAt: () => undefined,
    isUnsaved: () => false,
    loosePathOf: () => null,
    changesOf: () => null,
    pageOf: (page: number) => ({ title: page === 1 ? 'Trail guide' : '', url: 'https://me:pw@example.com/a?token=t', icon: null, sharedWith: null })
  } as unknown as PanelFacts
  const panels: PanelRef[] = [
    { kind: 'file', root: 'C:\\work', path: 'C:\\work\\src\\notes.md' },
    { kind: 'browser', page: 1 },
    { kind: 'browser', page: 2 },
    { kind: 'project', path: 'C:\\gone' }
  ]
  expect(besidePanels(panels, known).map(({ name }) => name)).toEqual(['notes.md', 'Trail guide', 'https://example.com/a'])
})

it('offers no answer where the host does not say what is asked', () => {
  const [row] = sidebarSessions([host([record(1)])], facts({ 1: { state: 'waiting' } }))
  expect(row?.asks).toEqual([{ id: 'session:1', child: null, request: null }])
})

it('says the computer it is given, and leaves one that is away where it was', () => {
  const rows = sidebarSessions(
    [host([record(1)], { computer: 'This PC' }), host([record(2)], { host: 'box', computer: 'build-box', away: true })],
    facts({ 2: { state: 'waiting' }, 1: { state: 'idle' } })
  )
  expect(rows.map(({ host: on, computer, away }) => [on, computer, away])).toEqual([
    ['box', 'build-box', true],
    ['local', 'This PC', false]
  ])
  expect(names([host([record(9)]), host([record(1)], { host: 'box', away: true })], { 1: { state: 'waiting' } })).toEqual(['s9', 's1'])
})

it('lists what runs outside Floti last, never on top', () => {
  const outside = [{ hostSessionId: null, backend: 'claude-code', key: '7', name: 'mine', cwd: 'C:\\x', activity: 'waiting', waitingFor: null, message: null, background: null } as LiveSession]
  const rows = sidebarSessions([host([record(1)], { outside })], facts())
  expect(rows.map(({ name, note }) => [name, note])).toEqual([
    ['s1', 'idle'],
    ['mine', 'outside Floti']
  ])
})

it('puts a group whose session needs the user first', () => {
  const rows = sidebarSessions([host([record(1), record(2)])], facts({ 2: { state: 'waiting' } }))
  const on = { host: 'local', computer: null, away: false, openBefore: undefined }
  const inside = { panels: 1, ended: [], arrangement: EMPTY_ARRANGEMENT }
  const groups = [
    { id: 'a', name: 'Morning', sessions: ['session:1'], ...inside },
    { id: 'b', name: 'On the road', sessions: ['session:1', 'session:2'], ...inside }
  ]
  expect(sidebarGroups([{ ...on, groups }], rows, { host: 'local', group: 'a' })).toMatchObject([
    { name: 'On the road', sessions: 2, needsYou: true, shown: false },
    { name: 'Morning', sessions: 1, needsYou: false, shown: true }
  ])
})

it('has a group’s sessions under it, one in two groups under both, and what it asks under the first', () => {
  const states = { 3: { state: 'waiting', prompt: PROMPT } } as const
  const rows = sidebarSessions([host([record(1), record(2), record(3), record(4)])], { ...facts(states), shownOf: (id) => (id === 'session:3' ? 'focused' : null) })
  const of = (id: string, ...sessions: number[]) => ({ id, name: id, sessions: sessions.map((each) => `session:${String(each)}`), panels: 2, ended: [], arrangement: EMPTY_ARRANGEMENT })
  const groups = sidebarGroups([{ host: 'local', computer: null, away: false, openBefore: undefined, groups: [of('a', 1, 2), of('b', 2, 3), of('c', 1, 3)] }], rows, { host: 'local', group: 'c' })
  expect(groups.map(({ id, rows: under }) => [id, under.map(({ name, asks, shown }) => [name, asks.length, shown])])).toEqual([
    ['b', [['s3', 1, null], ['s2', 0, null]]],
    ['c', [['s3', 0, 'focused'], ['s1', 0, null]]],
    ['a', [['s1', 0, null], ['s2', 0, null]]]
  ])
  expect(groups[0]!.rows[0]!.project).toBe('')
  expect(inNoGroup(rows, groups).map(({ name }) => name)).toEqual(['s4'])
  expect(overRequests(groups, inNoGroup(rows, groups))).toContain('session:3')
})

it('has what was open before there were panels after the groups, until it is opened', () => {
  const on = { host: 'local', computer: null, away: false, groups: [{ id: 'a', name: 'Morning', sessions: [], panels: 0, ended: [], arrangement: EMPTY_ARRANGEMENT }] }
  const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
  const openBefore = placePanel(arrangementOf(file('/work/a')), file('/work/b'), null, 'bottom')
  expect(sidebarGroups([{ ...on, openBefore }], [], null)).toMatchObject([
    { name: 'Morning', shown: false },
    { name: 'Open before', panels: 2, loose: true, layout: [{ y: 0, height: 0.5 }, { y: 0.5, height: 0.5 }] }
  ])
  expect(sidebarGroups([{ ...on, openBefore: undefined }], [], null)).toHaveLength(1)
})

it('tells what stands over the requests, with or without one of its own', () => {
  const over = (states: Record<number, Partial<SessionNow>>, more: Partial<SidebarFacts> = {}): string =>
    overRequests([], sidebarSessions([host([record(1), record(2), record(3)])], { ...facts(states), ...more }))
  const asks = { state: 'waiting', prompt: PROMPT } as const
  const before = over({ 1: asks })
  expect(over({})).toBe('')
  // Another that needs the user, with nothing to answer here, comes over it.
  expect(over({ 1: asks, 3: { state: 'waiting' } })).not.toBe(before)
  expect(over({ 1: asks }, { noticeOf: (_, id) => (id === 1 ? { key: 'limit', text: '', allowMore: null } : undefined) })).not.toBe(before)
  // What is under it moves nothing.
  expect(over({ 1: asks }, { noticeOf: (_, id) => (id === 2 ? { key: 'limit', text: '', allowMore: null } : undefined) })).toBe(before)
  // Groups that change places move it, those with no session too.
  const group = (id: string) => ({ id, name: id, sessions: [], panels: 0, ended: [], arrangement: EMPTY_ARRANGEMENT })
  const under = (...ids: string[]): string =>
    overRequests(sidebarGroups([{ host: 'local', computer: null, away: false, openBefore: undefined, groups: ids.map(group) }], [], null), sidebarSessions([host([record(1)])], facts({ 1: asks })))
  expect(under('a', 'b')).not.toBe(under('b', 'a'))
})

it('says nothing twice: no project that is the name, and a number only where terminals share one', () => {
  const terminal = (id: string, name: string, number?: number) => ({ folder: 'C:\\work\\app', id, name, apart: 'terminal', state: null, note: '', hint: '', shown: null, ...(number !== undefined && { number }) })
  const sessions = [record(1, { name: 'cove-web' }), record(2), record(3, { name: 'cove-web 2' })]
  const rows = sidebarSessions([{ ...host(sessions), terminals: [terminal('a', 'app', 1), terminal('b', 'app', 2), terminal('c', 'vite')] }], facts())
  expect(rows.map(({ name, project }) => [name, project])).toEqual([
    ['cove-web 2', ''],
    ['s2', 'cove-web'],
    ['cove-web', ''],
    ['app 1', ''],
    ['app 2', ''],
    ['vite', 'app']
  ])
  expect(rows.at(-1)?.drag).toMatchObject({ name: 'vite', icon: { kind: 'terminal' } })
})

it('has a terminal of a session, or of a child of it, under the session while it asks', () => {
  const sessions = [record(1), record(2, { parentId: 1 })]
  const ask = { id: 'terminal:4', child: 'claude', request: null }
  const [row] = sidebarSessions([host(sessions)], { ...facts(), terminalsAsking: (_, id) => (id === 2 ? [ask] : []) })
  expect(row).toMatchObject({ name: 's1', asks: [ask] })
})

it('lists what else is open with no session after the terminals', () => {
  const subject = { name: 'notes.md', icon: { kind: 'file' } as const, owner: null, facts: ['app'] }
  const rows = sidebarSessions([host([record(1)], { loose: [{ id: 'file:notes', subject, project: 'app' }] })], facts())
  expect(rows.map(({ kind, name, project, drag }) => [kind, name, project, drag === null])).toEqual([
    ['agent', 's1', 'cove-web', true],
    ['panel', 'notes.md', 'app', false]
  ])
  expect(rows[1]?.hint).toBe('notes.md\napp')
})

it('says of a terminal that it is one where a session has its name', () => {
  const terminal = (name: string) => ({ folder: 'C:/work/app', id: `t-${name}`, name, apart: 'terminal', state: null, note: '', hint: '', shown: null })
  const rows = sidebarSessions([{ ...host([record(1)]), terminals: [terminal('s1'), terminal('build')] }], facts({}))
  expect(rows.map(({ name, project }) => [name, project === 'Terminal'])).toEqual([['s1', false], ['s1', true], ['build', false]])
})
