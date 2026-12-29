import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { arrangementOf, openPanel, paneId, panelsOf, sessionRef, toSavedArrangement, type Arrangement, type PanelRef, type PaneRef, type SessionRecord, type SessionRef } from '@floti/core/types'
import type { KeptPanel, PanelShows } from '../../../../shared/host/protocol'
import { groupKey } from '../arrangements'
import { bridge } from '../bridge.testkit'
import { useArrangements } from '../useArrangements'
import { groupsWith, useGroupLists, useGroups, type Groups } from './useGroups'
import { useNewcomers } from './useNewcomers'
import { useTogether } from './useTogether'

vi.mock('../bridge', () => import('../bridge.testkit'))

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const NOTES = file('/work/notes.md')
const [ONE, TWO, THREE] = [sessionRef(1), sessionRef(2), sessionRef(3)]
/** 4 was started by 3. */
const ALL = [1, 2, 3, 4].map((id) => ({ id, thread: `t${String(id)}`, parentId: id === 4 ? 3 : null }) as SessionRecord)
let SESSIONS = ALL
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
  /** What the next ask of this kind is refused, once. */
  const refusing = new Set<string>()
  const mayRefuse = (channel: string): void => {
    if (refusing.delete(channel)) throw new Error('No.')
  }
  bridge.answer('groups:remove', ({ group }) => {
    mayRefuse('groups:remove')
    groups.splice(groups.findIndex(({ id }) => id === group), 1)
    queueMicrotask(() => act(tell))
  })
  bridge.answer('panels:add', ({ owner, shows }) => {
    mayRefuse('panels:add')
    const added = panel(shows)
    groups.find(({ id }) => id === (owner as { group: string }).group)?.panels.push(added)
    queueMicrotask(() => act(tell))
    return added
  })
  bridge.answer('panels:remove', ({ panel: gone }) => {
    mayRefuse('panels:remove')
    for (const group of groups) group.panels = group.panels.filter(({ id }) => id !== gone)
    queueMicrotask(() => act(tell))
  })
  bridge.answer('panels:keep', () => undefined)
  /** Closes the panel that shows this, as another device does. */
  const close = (group: string, is: (shows: PanelShows) => boolean): void => {
    const at = groups.find(({ id }) => id === group)!
    at.panels = at.panels.filter(({ shows }) => !is(shows))
  }
  return { tell, make, close, groups, refusing, drop: (id: string) => groups.splice(groups.findIndex((each) => each.id === id), 1), has: () => groups.map(({ name, panels }) => [name, panels.flatMap(({ shows }) => (shows.kind === 'session' ? [shows.session] : []))]) }
}

/** The window as App wires it, with session 1 on show and the notes beside session 2. */
async function start() {
  const host = playHost()
  const seen: string[] = []
  const listed = ({ id }: SessionRef): SessionRecord | undefined => SESSIONS.find((each) => each.id === id)
  const recordOf = listed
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
    // As it was drawn: what the host lists since is not in it yet.
    const drawnOf = SESSIONS
    const newcomers = useNewcomers(({ id }) => drawnOf.find((each) => each.id === id), { here: () => undefined, there: () => undefined })
    const arrangements = useArrangements({
      exists: (ref: PaneRef) => ref.kind !== 'session' || recordOf(ref) !== undefined,
      hasGroup: lists.has,
      hasTold: () => lists.known.has('local'),
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: (_, owner) => (/^c\d+$/.test(owner) ? sessionRef(Number(owner.slice(1))) : null),
      groupsOf: (ref) => groupsWith(lists, { host: 'local', id: ref.id, thread: newcomers.recordOf(ref)?.thread }),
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
    return { arrangements, groups, together, lists, newcomers }
  }
  const { result, rerender } = renderHook(useWindow)
  await waitFor(() => expect(result.current.arrangements.settled).toBe(true))
  return { host, result, rerender, seen, ids: () => panelsOf(result.current.arrangements.onShow).map(paneId).sort(), shown: () => result.current.arrangements.shown }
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
  SESSIONS = ALL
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

const [A, B, NEW] = [file('/work/a.ts'), file('/work/b.ts'), file('/work/new.ts')]
/** What the last run left, by owner. */
const left = (kept: Record<string, Arrangement>): void =>
  bridge.answer('ownArrangements:read', () => ({
    kept: Object.entries(kept).map(([owner, arrangement]) => ({ host: 'local', owner, layout: toSavedArrangement(arrangement) })),
    tabsBroughtOver: true
  }))
const own = (session: SessionRef, ...refs: PanelRef[]): Arrangement =>
  refs.reduce((now, ref) => openPanel(now, ref, { maker: session, keep: true }), arrangementOf(session))
const pair = openPanel(own(ONE, A), TWO, { keep: true })
const aside = (arrangement: Arrangement): string[] => arrangement.aside.map(paneId).sort()
const settleAll = async (): Promise<void> => {
  for (let turn = 0; turn < 6; turn += 1) await settle()
}

describe('what a session has open of its own, in its group', () => {
  it('comes minimized as a pair from before becomes one', async () => {
    left({ c1: pair, c2: own(TWO, B) })
    const { host, result, ids, shown } = await start()
    act(() => host.tell())
    act(() => result.current.arrangements.show(ONE))
    await waitFor(() => expect(shown()).toMatch(/^group:/))
    await settleAll()
    expect(ids()).toEqual(['session:1', 'session:2', paneId(A), paneId(B)].sort())
    expect(aside(result.current.arrangements.onShow)).toEqual([paneId(B)])
  })

  it.each(['shown at the start', 'shown later'])('comes into a group kept without it, %s', async (when) => {
    const group = openPanel(arrangementOf(ONE), TWO, { keep: true })
    left(when === 'shown later' ? { c3: arrangementOf(THREE), 'group:g1': group, c2: own(TWO, B) } : { 'group:g1': group, c2: own(TWO, B) })
    const { host, result, ids, shown } = await start()
    expect(host.make('Morning', ['t1', 't2'])).toBe('g1')
    act(() => host.tell())
    if (when === 'shown later') act(() => result.current.arrangements.show(TWO))
    await settleAll()
    expect(shown()).toBe(groupKey('local', 'g1'))
    expect(ids()).toEqual(['session:1', 'session:2', paneId(B)].sort())
    expect(aside(result.current.arrangements.onShow)).toEqual([paneId(B)])
  })

  it('comes with a session another device puts in', async () => {
    const { host, result, ids } = await apart()
    const id = host.make('Morning', ['t1'])
    act(() => host.tell())
    act(() => result.current.groups.show('local', id))
    await act(async () => void (await bridge.invoke('panels:add', { owner: { kind: 'group', group: id }, shows: { kind: 'session', session: 't2' }, kept: true })))
    await settleAll()
    expect(ids()).toEqual(['session:1', 'session:2', paneId(NOTES)].sort())
  })

  it('stays closed once it is closed there, here or on another device, now or while this one was off', async () => {
    const group = openPanel(openPanel(arrangementOf(ONE), TWO, { keep: true }), B, { maker: TWO, keep: true })
    const was = { ...group, marks: { ...group.marks, [paneId(B)]: { ...group.marks[paneId(B)]!, listed: true } } }
    left({ c3: arrangementOf(THREE), 'group:g1': was, c2: own(TWO, A, B, NEW) })
    const { host, result, ids } = await start()
    host.make('Morning', ['t1', 't2'])
    act(() => host.tell())
    act(() => result.current.arrangements.show(TWO))
    await settleAll()
    // B was closed elsewhere meanwhile. What this device alone had comes.
    expect(ids()).toEqual(['session:1', 'session:2', paneId(A), paneId(NEW)].sort())
    act(() => void result.current.arrangements.closeAt(groupKey('local', 'g1'), paneId(A)))
    await settleAll()
    host.close('g1', (shows) => shows.kind === 'file' && shows.path === '/work/new.ts')
    act(() => host.tell())
    await settleAll()
    act(() => result.current.arrangements.show(THREE))
    act(() => result.current.arrangements.show(TWO))
    await settleAll()
    expect(ids()).toEqual(['session:1', 'session:2'])
    act(() => result.current.groups.takeOut('local', 'g1', TWO))
    act(() => result.current.arrangements.show(TWO))
    expect(ids()).toEqual(['session:2'])
  })

  it('stays with another session that has it too, as one leaves', async () => {
    left({ c3: arrangementOf(THREE), c1: own(ONE, A), c2: own(TWO, A) })
    const { host, result, ids } = await start()
    const id = host.make('Morning', ['t1', 't2'])
    act(() => host.tell())
    act(() => result.current.groups.show('local', id))
    await settleAll()
    act(() => result.current.groups.takeOut('local', id, ONE))
    await settleAll()
    expect(ids()).toEqual(['session:2', paneId(A)].sort())
  })
})

describe('a group that is not open here', () => {
  const group = openPanel(openPanel(arrangementOf(ONE), TWO, { keep: true }), NEW, { maker: TWO, keep: true })
  beforeEach(() => left({ c3: arrangementOf(THREE), 'group:g1': group }))

  it('gives its sessions what was opened for them as it is removed here', async () => {
    const { host, result, ids } = await start()
    host.make('Morning', ['t1', 't2'])
    act(() => host.tell())
    act(() => result.current.groups.remove('local', 'g1'))
    await settleAll()
    expect(host.has()).toEqual([])
    act(() => result.current.arrangements.show(TWO))
    expect(ids()).toEqual(['session:2', paneId(NEW)].sort())
  })

  it('gives it to them when it is gone from the host', async () => {
    const { host, result, ids } = await start()
    act(() => host.tell())
    await settleAll()
    act(() => result.current.arrangements.show(TWO))
    expect(ids()).toEqual(['session:2', paneId(NEW)].sort())
  })
})

it('gives a session another device takes out what was opened for it', async () => {
  const { host, result, ids } = await apart()
  const id = host.make('Morning', ['t1', 't2'])
  act(() => host.tell())
  act(() => result.current.groups.show('local', id, TWO))
  act(() => result.current.arrangements.commit((now) => openPanel(now, NEW, { maker: TWO, keep: true })))
  await settleAll()
  host.close(id, (shows) => shows.kind === 'session' && shows.session === 't2')
  act(() => host.tell())
  host.close(id, (shows) => shows.kind === 'file')
  act(() => host.tell())
  await settleAll()
  act(() => result.current.arrangements.show(TWO))
  expect(ids()).toEqual(['session:2', paneId(NOTES), paneId(NEW)].sort())
})

describe('while the host has not answered', () => {
  /** Holds the answer until it is given. */
  const slowly = () => {
    let fail: (error: Error) => void = () => undefined
    bridge.answer('groups:add', () => new Promise<never>((_, reject) => (fail = reject)))
    return (): Promise<void> => act(async () => fail(new Error('No.')))
  }

  it('keeps what was opened and closed since, where it then refuses', async () => {
    const app = await apart()
    act(() => app.result.current.arrangements.commit((now) => openPanel(now, A, { maker: ONE, keep: true })))
    const refuse = slowly()
    act(() => app.result.current.arrangements.place(TWO, null, 'right'))
    await settle()
    act(() => app.result.current.arrangements.commit((now) => openPanel(now, NEW, { maker: ONE, keep: true })))
    act(() => void app.result.current.arrangements.closeAt('session:1', paneId(A)))
    await refuse()
    await settleAll()
    expect([app.shown(), app.ids()]).toEqual(['session:1', ['session:1', paneId(NEW)].sort()])
    expect(problems).toHaveBeenCalledTimes(1)
  })

  it('is over once the one that came is closed again', async () => {
    const app = await apart()
    const refuse = slowly()
    act(() => app.result.current.arrangements.place(TWO, null, 'right'))
    await settle()
    act(() => void app.result.current.arrangements.closeAt('session:1', 'session:2'))
    expect(app.result.current.arrangements.all.get('session:1')).toMatchObject({ coming: undefined })
    expect(app.ids()).toEqual(['session:1'])
    act(() => app.result.current.arrangements.commit((now) => openPanel(now, NEW, { maker: ONE, keep: true })))
    await refuse()
    await settleAll()
    expect(app.ids()).toEqual(['session:1', paneId(NEW)].sort())
  })
})

it('shows a session resumed from History in its group at once', async () => {
  SESSIONS = ALL.filter(({ id }) => id !== 2)
  const { host, result, rerender, ids, shown } = await start()
  const id = host.make('Morning', ['t1', 't2'])
  act(() => host.tell())
  act(() => result.current.arrangements.show(THREE))
  // It is adopted and shown in one go, as the host answers.
  const back = { id: 12, thread: 't2', parentId: null } as SessionRecord
  act(() => {
    result.current.newcomers.adopt('local', back)
    SESSIONS = [...SESSIONS, back]
    result.current.arrangements.show(sessionRef(12))
    rerender()
  })
  await settleAll()
  expect([shown(), ids()]).toEqual([groupKey('local', id), ['session:1', 'session:12']])
})

it('asks for a group once, though the window is drawn between its host’s two lists', async () => {
  const { host, result, shown } = await apart()
  const add = vi.fn(({ name, sessions }: { name: string; sessions: string[] }) => ({ id: host.make(name, sessions), name, createdAt: '' }))
  bridge.answer('groups:add', add)
  act(() => result.current.arrangements.place(TWO, null, 'right'))
  await settleAll()
  await act(async () => bridge.emit('groups:list', { groups: host.groups.map(({ id, name }) => ({ id, name, createdAt: '' })) }))
  await settleAll()
  act(() => host.tell())
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  await settleAll()
  expect(add).toHaveBeenCalledTimes(1)
})

it('asks for a refused pair again the next time it is shown or something joins it, and not before', async () => {
  left({ c1: pair })
  const { host, result, shown } = await start()
  const add = vi.fn(() => {
    throw new Error('No.')
  })
  bridge.answer('groups:add', add)
  act(() => host.tell())
  act(() => result.current.arrangements.show(ONE))
  await settleAll()
  act(() => host.tell())
  act(() => result.current.arrangements.commit((now) => openPanel(now, NEW, { maker: ONE, keep: true })))
  await settleAll()
  expect(add).toHaveBeenCalledTimes(1)
  act(() => result.current.arrangements.place(THREE, null, 'right'))
  await settleAll()
  expect(add).toHaveBeenCalledTimes(2)
  expect(panelsOf(result.current.arrangements.onShow).map(paneId)).toEqual(expect.arrayContaining(['session:1', 'session:2', paneId(NEW)]))
  act(() => result.current.arrangements.show(THREE))
  await settleAll()
  act(() => result.current.arrangements.show(ONE))
  await settleAll()
  expect(add).toHaveBeenCalledTimes(3)
  expect(shown()).toBe('session:1')
})

it('keeps the first of two groups that two devices made of one pair, and removes the one it made', async () => {
  left({ c1: pair })
  const { host, result, shown } = await start()
  let first = ''
  bridge.answer('groups:add', ({ name, sessions }) => {
    // The other device's came a moment sooner.
    first = host.make(name, sessions)
    const id = host.make(name, sessions)
    queueMicrotask(() => act(host.tell))
    return { id, name, createdAt: '' }
  })
  act(() => host.tell())
  act(() => result.current.arrangements.show(ONE))
  await settleAll()
  expect(shown()).toBe(groupKey('local', first))
  expect(host.groups.map(({ id }) => id)).toEqual([first])
})

it('removes a group of three that Floti named once one is left', async () => {
  left({ c1: openPanel(pair, THREE, { keep: true }) })
  const { host, result, shown } = await start()
  act(() => host.tell())
  act(() => result.current.arrangements.show(ONE))
  await waitFor(() => expect(shown()).toMatch(/^group:/))
  await settleAll()
  const { group } = result.current.arrangements
  expect(host.has()).toEqual([['s1, s2, s3', ['t1', 't2', 't3']]])
  act(() => result.current.groups.takeOut('local', group!, THREE))
  await settleAll()
  expect(host.has()).toEqual([['s1, s2, s3', ['t1', 't2']]])
  act(() => result.current.groups.takeOut('local', group!, TWO))
  await settleAll()
  expect(host.has()).toEqual([])
})

describe('a session put in a group from the sidebar', () => {
  const putIn = async (app: Awaited<ReturnType<typeof apart>>, group: string, session: SessionRef, from?: string): Promise<void> => {
    await act(async () => app.result.current.groups.putIn('local', group, session, from))
    await settleAll()
  }
  it.each(['never opened', 'opened before', 'on show'])('joins one that was %s, with its own panels minimized, and nothing else moves', async (when) => {
    const app = await apart()
    const { host, result, ids, shown } = app
    const id = host.make('Morning', ['t3'])
    act(() => host.tell())
    if (when !== 'never opened') act(() => result.current.groups.show('local', id))
    if (when === 'opened before') act(() => result.current.arrangements.show(ONE))
    await settleAll()
    const before = [shown(), result.current.arrangements.onShow.tiled.focused]
    await putIn(app, id, TWO)
    expect([shown(), result.current.arrangements.onShow.tiled.focused]).toEqual(before)
    if (when !== 'on show') expect(ids()).toEqual(['session:1'])
    expect(host.has()).toEqual([['Morning', ['t3', 't2']]])
    act(() => result.current.groups.show('local', id))
    await settleAll()
    expect(ids()).toEqual(['session:2', 'session:3', paneId(NOTES)].sort())
    expect(aside(result.current.arrangements.onShow)).toEqual([paneId(NOTES)])
    expect(problems).not.toHaveBeenCalled()
  })

  /** Session 2 in group `from`, with a file opened for it there, and group `to` with session 3. */
  async function between(name: string) {
    const app = await apart()
    const { host, result } = app
    const [from, to] = [host.make(name, ['t1', 't2']), host.make('Evening', ['t3'])]
    act(() => host.tell())
    act(() => result.current.groups.show('local', from, ONE))
    act(() => result.current.arrangements.commit((now) => openPanel(now, NEW, { maker: TWO, keep: true, focus: false })))
    await settleAll()
    return { ...app, from, to }
  }

  it('moves from another, with what was opened for it there', async () => {
    const app = await between('Morning')
    await putIn(app, app.to, TWO, app.from)
    expect(app.host.has()).toEqual([['Morning', ['t1']], ['Evening', ['t3', 't2']]])
    expect([app.shown(), app.ids()]).toEqual([groupKey('local', app.from), ['session:1']])
    act(() => app.result.current.groups.show('local', app.to))
    await settleAll()
    expect(app.ids()).toEqual(['session:2', 'session:3', paneId(NOTES), paneId(NEW)].sort())
  })

  it('has the group it leaves go with its last pair, where Floti named that', async () => {
    const app = await between('s1, s2')
    await putIn(app, app.to, TWO, app.from)
    expect(app.host.has()).toEqual([['Evening', ['t3', 't2']]])
    expect([app.shown(), app.ids()]).toEqual(['session:1', ['session:1']])
  })

  it.each([
    ['the group does not take it', 'Morning', 'panels:add'],
    ['the other does not let it go', 'Morning', 'panels:remove'],
    ['the other does not go', 's1, s2', 'groups:remove']
  ] as const)('stays where it was, and says why, where %s', async (_, name, refused) => {
    const app = await between(name)
    const before = [app.shown(), app.ids(), app.result.current.arrangements.onShow.tiled.focused]
    const had = app.host.has()
    app.host.refusing.add(refused)
    await putIn(app, app.to, TWO, app.from)
    expect(problems.mock.calls).toEqual([['No.']])
    expect(app.host.has()).toEqual(had)
    expect([app.shown(), app.ids(), app.result.current.arrangements.onShow.tiled.focused]).toEqual(before)
    act(() => app.result.current.groups.show('local', app.to))
    await settleAll()
    expect(app.ids()).toEqual(['session:3'])
  })
})
