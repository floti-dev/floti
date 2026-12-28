import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, openPanel, paneId, panelsOf, sessionRef, toSavedArrangement, type PanelRef, type PaneRef, type SessionRecord, type SessionRef } from '@floti/core/types'
import type { KeptPanel, PanelShows } from '../../../../shared/host/protocol'
import { groupKey } from '../arrangements'
import { bridge } from '../bridge.testkit'
import { useArrangements } from '../useArrangements'
import { groupsWith, useGroupLists, useGroups, type Groups } from './useGroups'
import { useTogether } from './useTogether'

vi.mock('../bridge', () => import('../bridge.testkit'))

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const NOTES = file('/work/notes.md')
const [ONE, TWO, THREE] = [sessionRef(1), sessionRef(2), sessionRef(3)]
/** 4 was started by 3. */
const SESSIONS = [1, 2, 3, 4].map((id) => ({ id, thread: `t${String(id)}`, parentId: id === 4 ? 3 : null }) as SessionRecord)
const problems = vi.fn()

/** The host's groups, as it keeps and tells them. */
function playHost() {
  let next = 0
  const groups: { id: string; name: string; panels: KeptPanel[] }[] = []
  const tell = (): void => {
    bridge.emit('groups:list', { groups: groups.map(({ id, name }) => ({ id, name, createdAt: '' })) })
    bridge.emit('panels:list', { owners: groups.map(({ id, panels }) => ({ owner: { kind: 'group', group: id }, panels })) })
  }
  const panel = (shows: PanelShows): KeptPanel => {
    const session = shows.kind === 'session' ? Number(shows.session.slice(1)) : null
    return {
      id: (next += 1),
      shows,
      maker: null,
      kept: true,
      openedAt: '',
      session: session === null ? null : { id: session, name: '', conversationId: `c${String(session)}`, backend: 'codex' }
    }
  }
  const make = (name: string, threads: string[]): string => {
    const id = `g${String((next += 1))}`
    groups.push({ id, name, panels: threads.map((session) => panel({ kind: 'session', session })) })
    return id
  }
  bridge.answer('groups:add', ({ name, sessions }) => {
    const id = make(name, sessions)
    // It answers before it tells.
    queueMicrotask(() => act(tell))
    return { id, name, createdAt: '' }
  })
  bridge.answer('groups:remove', ({ group }) => {
    groups.splice(groups.findIndex(({ id }) => id === group), 1)
    queueMicrotask(() => act(tell))
  })
  bridge.answer('panels:add', ({ owner, shows }) => {
    const added = panel(shows)
    groups.find(({ id }) => id === (owner as { group: string }).group)?.panels.push(added)
    queueMicrotask(() => act(tell))
    return added
  })
  bridge.answer('panels:remove', ({ panel: gone }) => {
    for (const group of groups) group.panels = group.panels.filter(({ id }) => id !== gone)
    queueMicrotask(() => act(tell))
  })
  bridge.answer('panels:keep', () => undefined)
  return { tell, make, drop: (id: string) => groups.splice(groups.findIndex((each) => each.id === id), 1), has: () => groups.map(({ name, panels }) => [name, panels.flatMap(({ shows }) => (shows.kind === 'session' ? [shows.session] : []))]) }
}

/** The window as App wires it, with session 1 on show and the notes beside session 2. */
async function start() {
  const host = playHost()
  const seen: string[] = []
  const recordOf = ({ id }: SessionRef): SessionRecord | undefined => SESSIONS.find((each) => each.id === id)
  const parentOf = (ref: SessionRef): SessionRef | null | undefined => {
    const record = recordOf(ref)
    return record === undefined ? undefined : record.parentId == null ? null : sessionRef(record.parentId)
  }
  const nameOf = ({ id }: SessionRef): string => `s${String(id)}`
  const threadOf = (ref: SessionRef): string | undefined => recordOf(ref)?.thread
  const hasTold = (): boolean => true
  let latest: Groups | null = null
  const useWindow = () => {
    const lists = useGroupLists(['local'])
    const arrangements = useArrangements({
      exists: (ref: PaneRef) => ref.kind !== 'session' || recordOf(ref) !== undefined,
      hasGroup: lists.has,
      hasTold: () => lists.known.has('local'),
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: () => null,
      groupsOf: (ref) => groupsWith(lists, { host: 'local', id: ref.id, thread: threadOf(ref) }),
      settleGroup: (on, group, arrangement) => latest?.settled(on, group, arrangement) ?? arrangement,
      parentOf,
      earlier: { saved: null, ownerOf: () => null }
    })
    const groups = useGroups({
      lists,
      hasTold,
      factsOf: (on) => ({ host: on, sessions: SESSIONS, terminals: [], awaited: [], rootOf: () => '/work', terminalId: () => 40 }),
      arrangements,
      sessionNames: () => ['s1', 's2', 's3'],
      nameOf,
      onProblem: problems
    })
    latest = groups
    const together = useTogether({ lists, hasTold, arrangements, threadOf, nameOf, onProblem: problems })
    // What was drawn, each time it was: a panel twice or not at all would show here.
    const drawn = arrangements.onShow.tiled.places.map(({ id, ref }) => `${String(id)} ${paneId(ref)}`).join(', ')
    if (seen.at(-1) !== drawn) seen.push(drawn)
    return { arrangements, groups, together, lists }
  }
  const { result } = renderHook(useWindow)
  await waitFor(() => expect(result.current.arrangements.settled).toBe(true))
  return { host, result, seen, ids: () => panelsOf(result.current.arrangements.onShow).map(paneId).sort(), shown: () => result.current.arrangements.shown }
}

const settle = (): Promise<void> => act(async () => void (await new Promise<void>((resolve) => queueMicrotask(resolve))))
async function apart() {
  const app = await start()
  act(() => app.host.tell())
  act(() => app.result.current.arrangements.show(TWO))
  act(() => app.result.current.arrangements.commit((now) => openPanel(now, NOTES, { maker: TWO, keep: true })))
  act(() => app.result.current.arrangements.show(ONE))
  return app
}

beforeEach(() => {
  problems.mockClear()
  bridge.reset()
  bridge.answer('ownArrangements:read', () => ({ kept: [], tabsBroughtOver: true }))
  bridge.answer('ownArrangements:write', () => undefined)
  bridge.answer('ownArrangements:remove', () => undefined)
})
afterEach(cleanup)

it('makes a group of two sessions at once, whose panels stand still as the host answers, and asks for its name', async () => {
  const { host, result, seen, ids, shown } = await apart()
  act(() => result.current.arrangements.place(TWO, null, 'right'))
  const dropped = seen.length
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  await settle()
  expect(host.has()).toEqual([['s1, s2', ['t1', 't2']]])
  expect(bridge.invoked('groups:add')).toHaveLength(1)
  expect(ids()).toEqual([paneId(NOTES), 'session:1', 'session:2'].sort())
  expect(seen.length).toBe(dropped)
  expect(result.current.together.naming).toBe(shown())
  // Going on leaves the name, and coming back does not ask again.
  act(() => result.current.arrangements.show(THREE))
  expect(shown()).toBe('session:3')
  act(() => result.current.arrangements.show(TWO))
  expect(shown()).toMatch(/^group:/)
  expect(result.current.together.naming).toBeNull()
})

it('puts everything back where the host makes no group', async () => {
  const { result, ids, shown } = await apart()
  bridge.answer('groups:add', () => {
    throw new Error('No.')
  })
  act(() => result.current.arrangements.place(TWO, null, 'right'))
  await waitFor(() => expect(problems).toHaveBeenCalledWith('No.'))
  expect([shown(), ids()]).toEqual(['session:1', ['session:1']])
})

it('uses a group another device made of the same sessions, for an arrangement from before', async () => {
  const both = openPanel(arrangementOf(ONE), TWO, { keep: true })
  bridge.answer('ownArrangements:read', () => ({ kept: [{ host: 'local', owner: 'c1', layout: toSavedArrangement(both) }], tabsBroughtOver: true }))
  const { host, result, ids, shown } = await start()
  const id = host.make('Phone', ['t1', 't2'])
  act(() => host.tell())
  act(() => result.current.arrangements.show(ONE))
  await waitFor(() => expect(shown()).toBe(groupKey('local', id)))
  await settle()
  expect(ids()).toEqual(['session:1', 'session:2'])
  expect(bridge.invoked('groups:add')).toEqual([])
  expect(result.current.together.naming).toBeNull()
})

it('makes no group of a child, beside its parent or another session', async () => {
  const { host, result, shown } = await apart()
  act(() => result.current.arrangements.place(sessionRef(4), null, 'right'))
  await settle()
  expect([host.has(), shown()]).toEqual([[], 'session:1'])
})

it('takes one out with what is its, and removes the group with its last pair', async () => {
  const { host, result, ids, shown } = await apart()
  act(() => result.current.arrangements.place(TWO, null, 'right'))
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  await settle()
  const { group } = result.current.arrangements
  act(() => result.current.groups.takeOut('local', group!, TWO))
  expect([shown(), ids()]).toEqual(['session:1', ['session:1']])
  await settle()
  expect(host.has()).toEqual([])
  act(() => result.current.arrangements.show(TWO))
  expect([shown(), ids()]).toEqual(['session:2', [paneId(NOTES), 'session:2'].sort()])
})

it('has the group on show again when the host does not remove it', async () => {
  const { result, ids, shown } = await apart()
  act(() => result.current.arrangements.place(TWO, null, 'right'))
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  await settle()
  const [group, before] = [result.current.arrangements.group!, ids()]
  bridge.answer('groups:remove', () => {
    throw new Error('No.')
  })
  act(() => result.current.groups.takeOut('local', group, TWO))
  await waitFor(() => expect(problems).toHaveBeenCalledWith('No.'))
  expect([shown(), ids()]).toEqual([groupKey('local', group), before])
})

it('keeps a group a person named with one session, which the host is told of', async () => {
  const { host, result, shown } = await apart()
  const id = host.make('Morning', ['t1', 't2'])
  act(() => host.tell())
  act(() => result.current.groups.show('local', id, TWO))
  expect(shown()).toBe(groupKey('local', id))
  act(() => result.current.groups.takeOut('local', id, TWO))
  await settle()
  await waitFor(() => expect(host.has()).toEqual([['Morning', ['t1']]]))
})

it('gives sessions what was opened for them when another device removes their group', async () => {
  const { host, result, shown } = await apart()
  const id = host.make('Morning', ['t1', 't2'])
  act(() => host.tell())
  act(() => result.current.groups.show('local', id, TWO))
  act(() => result.current.arrangements.commit((now) => openPanel(now, file('/work/new.ts'), { maker: TWO, keep: true })))
  await settle()
  host.drop(id)
  act(() => host.tell())
  await settle()
  expect(shown()).not.toBe(groupKey('local', id))
  act(() => result.current.arrangements.show(TWO))
  expect(panelsOf(result.current.arrangements.onShow).map(paneId)).toContain(paneId(file('/work/new.ts')))
})

it('makes a group of the one session on show for the + over Groups', async () => {
  const { host, result, shown } = await apart()
  act(() => result.current.together.makeOf('Morning'))
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  expect(host.has()).toEqual([['Morning', ['t1']]])
})
