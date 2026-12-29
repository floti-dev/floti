import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { useState } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { closePanel, focusedPanel, focusPanel, openPanel, paneId, panelsOf, sessionRef, type PanelRef, type PaneRef, type SessionRecord } from '@floti/core/types'
import desktopTable from '../../../../../../../crates/host/src/server/desktop_tools.json'
import type { KeptPanel } from '../../../../shared/host/protocol'
import type { BrowserState } from '../../../../shared/ipc'
import { useAgentToast } from '../agents/useAgentToast'
import { groupKey } from '../arrangements'
import { bridge } from '../bridge.testkit'
import { useGroupLists, useGroups } from '../groups/useGroups'
import type { DesktopToolResult } from '../host/desktopTools'
import type { PanelFacts } from '../panels/panelSubject'
import { useArrangements } from '../useArrangements'
import { plainTitle } from './describe'
import { STEP_NAMES, STEPS_MAX } from './steps'
import { useAgentArranging, useArrangingTools, type ArrangingDeps } from './useAgentArranging'

vi.mock('../bridge', () => import('../bridge.testkit'))

const PROMPT = 'delete the staging database'
/** Sessions 1 to 4, each with what its record holds of its conversation. */
const SESSIONS = [1, 2, 3, 4].map(
  (id) => ({ id, name: PROMPT, cwd: '/work', label: id === 3 ? null : `s${String(id)}`, thread: `t${String(id)}`, parentId: null, claudeSessionId: `conversation-${String(id)}`, prompt: PROMPT }) as unknown as SessionRecord
)
const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })

/** The host's groups, kept as the host keeps them: it tells its lists before it answers. */
function playHost() {
  let next = 0
  let groups: Array<{ id: string; name: string; createdAt: string }> = []
  let panels: Array<{ group: string; panel: KeptPanel }> = []
  let isLate = false
  const tell = (): void => {
    if (isLate) setTimeout(said)
    else said()
  }
  const said = (): void => {
    bridge.emit('groups:list', { groups })
    bridge.emit('panels:list', {
      owners: groups.map(({ id }) => ({ owner: { kind: 'group', group: id }, panels: panels.filter(({ group }) => group === id).map(({ panel }) => panel) }))
    })
  }
  const add = (group: string, shows: KeptPanel['shows']): KeptPanel => {
    const there = panels.find((each) => each.group === group && JSON.stringify(each.panel.shows) === JSON.stringify(shows))?.panel
    if (there !== undefined) return there
    const panel = { id: (next += 1), shows, maker: null, kept: true, openedAt: '', session: null } as KeptPanel
    panels = [...panels, { group, panel }]
    return panel
  }
  bridge.answer('groups:add', ({ name, sessions }) => {
    const group = { id: `g${String((next += 1))}`, name, createdAt: '' }
    groups = [...groups, group]
    for (const session of sessions) add(group.id, { kind: 'session', session })
    tell()
    return group
  })
  bridge.answer('groups:rename', ({ group, name }) => {
    groups = groups.map((each) => (each.id === group ? { ...each, name } : each))
    tell()
  })
  bridge.answer('groups:remove', ({ group }) => {
    groups = groups.filter(({ id }) => id !== group)
    panels = panels.filter((each) => each.group !== group)
    tell()
  })
  bridge.answer('groups:order', ({ groups: ids }) => {
    groups = [...ids.flatMap((id) => groups.filter((each) => each.id === id)), ...groups.filter(({ id }) => !ids.includes(id))]
    tell()
  })
  bridge.answer('panels:add', ({ owner, shows }) => {
    const panel = add((owner as { group: string }).group, shows)
    tell()
    return panel
  })
  bridge.answer('panels:keep', () => undefined)
  const remove = ({ panel }: { panel: number }): void => {
    panels = panels.filter((each) => each.panel.id !== panel)
    tell()
  }
  bridge.answer('panels:remove', remove)
  return {
    tell,
    /** From now on it answers first and tells its lists after. */
    late: () => (isLate = true),
    /** From now on it lets no panel go until what this returns is called. */
    holdRemovals: () => {
      let release!: () => void
      const released = new Promise<void>((resolve) => (release = resolve))
      bridge.answer('panels:remove', async (asked) => {
        await released
        remove(asked)
      })
      return release
    },
    has: () => groups.map(({ id, name }) => [name, panels.filter(({ group }) => group === id).flatMap(({ panel: { shows } }) => (shows.kind === 'session' ? [shows.session] : []))] as const)
  }
}

const letGo = vi.fn()
const goTo = vi.fn()
const openPage = vi.fn(async ({ url }: { url?: string }) => ({ id: 7, url }) as BrowserState | null)
const closePage = vi.fn()
let terminal = 0
const nextTerminal = (): number => (terminal += 1)
const showFile = vi.fn()
const floatQuietly = vi.fn(async (_ids: readonly string[], commit: () => void) => (commit(), true))
/** What the web page says it is called. */
let pageTitle = 'A page'

/** Runs what waits for the window to be drawn, which `act` puts off until its end. */
async function drawing<T>(run: () => Promise<T>): Promise<T> {
  const env = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
  env.IS_REACT_ACT_ENVIRONMENT = false
  try {
    return await run()
  } finally {
    env.IS_REACT_ACT_ENVIRONMENT = true
  }
}

/** The window with session 1 on show, wired as App wires it. */
async function start() {
  const host = playHost()
  const names = (): string[] => SESSIONS.map(({ id }) => `s${String(id)}`)
  const useWindow = () => {
    const lists = useGroupLists(['local'])
    const arrangements = useArrangements({
      exists: (ref: PaneRef) => ref.kind !== 'session' || SESSIONS.some(({ id }) => id === ref.id),
      hasGroup: lists.has,
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: () => null,
      earlier: { saved: null, ownerOf: () => null }
    })
    const groups = useGroups({
      lists,
      hasTold: () => true,
      factsOf: (on) => ({ host: on, sessions: SESSIONS, terminals: [], awaited: [], rootOf: () => '/work', terminalId: () => 40 }),
      arrangements,
      sessionNames: names,
      nameOf: ({ id }) => `s${String(id)}`,
      onProblem: () => undefined
    })
    const { toasts, raise, runUndo, close } = useAgentToast()
    /** The newest toast: the last call's. */
    const newest = toasts.at(-1) ?? null
    const toast = {
      toast: newest,
      raise,
      runUndo: () => runUndo(newest!.key),
      close: () => {
        if (newest !== null) close(newest.key)
      }
    }
    const tools = useArrangingTools()
    const [closed, setClosed] = useState<readonly PanelRef[]>([])
    useAgentArranging(tools, {
      arrangements,
      groups,
      lists,
      closing: { letGo },
      browsers: { open: openPage, close: closePage, availability: { available: true }, views: new Map() },
      windows: { floatQuietly, inFrontNow: () => null, raise: goTo },
      facts: {
        sessionOf: (ref: { id: number }) => ({ name: `s${String(ref.id)}` }),
        projectOf: () => 'work',
        pluginOf: () => ({ name: 'Board', icon: null, tabs: { item: { title: 'Item' } } }),
        isUnsaved: () => false,
        changesOf: () => null,
        loosePathOf: () => null,
        hostName: (id: string) => id,
        pageOf: () => ({ title: pageTitle, url: 'https://me:secret@example.com/a?token=abc#here', icon: null, sharedWith: null })
      } as unknown as PanelFacts,
      sessionOf: ({ id }) => SESSIONS.find((each) => each.id === id),
      sessionNames: names,
      lineOf: (on, id) => [sessionRef(id, on)],
      hasArtifact: () => false,
      nextTerminal,
      pluginOf: () => undefined,
      settings: { browserReach: 'web', browserMcpLocalOnly: false },
      keyboardToPanel: () => goTo(null),
      raiseToast: toast.raise,
      setOpening: () => undefined,
      setClosed,
      showFile
    } satisfies ArrangingDeps)
    return { arrangements, groups, toast, tools, closed }
  }
  const { result } = renderHook(useWindow)
  await waitFor(() => expect(result.current.arrangements.settled).toBe(true))
  act(() => host.tell())
  act(() => result.current.arrangements.show(sessionRef(1)))
  act(() => result.current.arrangements.commit((now) => openPanel(now, file('/work/a.ts'), { focus: false, keep: true })))
  const call = (tool: 'desktop_panels' | 'desktop_arrange', given: unknown): Promise<DesktopToolResult> =>
    drawing(() => result.current.tools.handlers[tool]!({ host: 'local', session: 1, tool, arguments: given }))
  const window = () => result.current.arrangements.now()
  return { host, result, call, window, arrange: (...steps: unknown[]) => call('desktop_arrange', { steps }) }
}
type Started = Awaited<ReturnType<typeof start>>

const textOf = ({ content }: DesktopToolResult): string => content[0]!.text
const saidIn = ({ content }: DesktopToolResult) => JSON.parse(content[1]!.text) as { groups: unknown[]; arrangements: Array<{ panels: Array<Record<string, unknown>> }> }
const panelsAt = ({ window }: Started, key: string): string[] => panelsOf(window().all.get(key)!.arrangement).map(paneId)
const layout = ({ window }: Started): string =>
  JSON.stringify([...window().all].filter(([key]) => key.startsWith('session')).map(([key, { arrangement: { tiled, floating, zoomed } }]) => [key, tiled.root, tiled.places, floating, zoomed]))
const undo = ({ result }: Started): Promise<void> => drawing(() => result.current.toast.runUndo())

beforeEach(() => {
  vi.clearAllMocks()
  pageTitle = 'A page'
  bridge.reset()
  bridge.answer('ownArrangements:read', () => ({ kept: [], tabsBroughtOver: true }))
  bridge.answer('ownArrangements:write', () => undefined)
  bridge.answer('ownArrangements:remove', () => undefined)
  bridge.answer('window:keysRest', () => true)
})
afterEach(cleanup)

it('makes a group of three with one on the right in one call, and one Undo takes it all back', async () => {
  const app = await start()
  const before = layout(app)
  const answer = await app.arrange(
    { do: 'group_make', name: 'Release', sessions: [2, 3, 4], ref: 'release' },
    { do: 'move', group: 'release', panel: 'session:4', side: 'right' },
    { do: 'close', panel: paneId(file('/work/a.ts')) }
  )
  expect(answer.isError).toBeUndefined()
  expect(app.host.has()).toEqual([['Release', ['t2', 't3', 't4']]])
  expect(saidIn(answer).groups).toEqual([{ id: expect.any(String), name: 'Release', sessions: [2, 3, 4] }])
  const group = [...app.window().all.keys()].find((key) => key.startsWith('group:'))!
  expect(panelsAt(app, group).at(-1)).toBe('session:4')
  expect(app.window().shown).toBe('session:1')
  await waitFor(() =>
    expect(app.result.current.toast.toast).toMatchObject({ title: 's1 arranged your panels', detail: 'Made the group Release\nMoved s4\nClosed a.ts' })
  )

  await undo(app)
  await waitFor(() => expect(app.result.current.toast.toast).toBeNull())
  expect(app.host.has()).toEqual([])
  expect([...app.window().all.keys()]).toEqual(['session:1'])
  expect(layout(app)).toBe(before)
  // The file is there again, so nothing of it is let go.
  expect(letGo).not.toHaveBeenCalled()
})

it('makes a group of its session and one opened beside it, and removes it with its last pair, each with Undo', async () => {
  const app = await start()
  expect((await app.arrange({ do: 'open', panel: 'session:2' })).isError).toBeUndefined()
  expect(app.host.has()).toEqual([['s1, s2', ['t1', 't2']]])
  expect(app.window().shown).toMatch(/^group:/)
  await waitFor(() => expect(app.result.current.toast.toast).not.toBeNull())
  await undo(app)
  await waitFor(() => expect(app.host.has()).toEqual([]))
  expect([app.window().shown, panelsAt(app, 'session:1')]).toEqual(['session:1', ['session:1', paneId(file('/work/a.ts'))]])

  const [made] = saidIn(await app.arrange({ do: 'open', panel: 'session:2' })).groups as Array<{ id: string }>
  await app.arrange({ do: 'group_take_out', group: made!.id, sessions: [2] })
  expect(app.host.has()).toEqual([])
  expect(app.window().shown).toBe('session:1')
  expect(panelsAt(app, 'session:1')).toEqual(['session:1', paneId(file('/work/a.ts'))])
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toContain('Took s2 out'))
  await undo(app)
  await waitFor(() => expect(app.host.has()).toEqual([['s1, s2', ['t1', 't2']]]))
  expect(app.window().shown).toMatch(/^group:/)
})

it('opens a terminal under one number however often the step is planned, and Undo takes it away', async () => {
  terminal = 0
  const app = await start()
  const before = layout(app)
  expect((await app.arrange({ do: 'open', terminal: '/work' }, { do: 'open', terminal: '/work' })).isError).toBeUndefined()
  expect(panelsAt(app, 'session:1').filter((id) => id.startsWith('terminal'))).toHaveLength(2)
  expect(terminal).toBe(2)
  await waitFor(() => expect(app.result.current.toast.toast).not.toBeNull())
  await undo(app)
  await waitFor(() => expect(layout(app)).toBe(before))
})

it('puts a removed group, a name, an order and a session taken out back', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'A', sessions: [2, 3] }, { do: 'group_make', name: 'B', sessions: [4] }, { do: 'group_make', name: 'C' })
  const [a, b, c] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  await app.arrange(
    { do: 'group_take_out', group: a!.id, sessions: [3] },
    { do: 'group_remove', group: b!.id },
    { do: 'group_rename', group: c!.id, name: 'Last' },
    { do: 'group_add', group: c!.id, sessions: [3] },
    { do: 'group_order', groups: [c!.id] }
  )
  await waitFor(() => expect(app.result.current.toast.toast?.detail?.split('\n').slice(3)).toEqual([expect.stringContaining('Last'), '1 more']))
  await waitFor(() => expect(app.host.has()).toEqual([['Last', ['t3']], ['A', ['t2']]]))
  // The call before it had a toast too, which is the newest until this one is drawn.
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toContain('Took s3 out of A'))
  await undo(app)
  await waitFor(() => expect(app.host.has().map(([name, sessions]) => [name, [...sessions].sort()])).toEqual([['A', ['t2', 't3']], ['B', ['t4']], ['C', []]]))
  expect(panelsAt(app, groupKey('local', a!.id))).toEqual(['session:2', 'session:3'])
})

it('puts a session back in its group when Undo comes before the host has let it go', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'A', sessions: [2, 3] })
  const [a] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  const letsGo = app.host.holdRemovals()
  await app.arrange({ do: 'group_take_out', group: a!.id, sessions: [3] })
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toBe('Took s3 out of A'))
  const undone = undo(app)
  // By the time another call was answered, Undo has nothing left to do but wait.
  await app.call('desktop_panels', {})
  expect(app.host.has()).toEqual([['A', ['t2', 't3']]])
  expect(panelsAt(app, groupKey('local', a!.id))).toEqual(['session:2'])
  letsGo()
  await undone
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toContain('Made the group A'))
  expect(app.host.has()).toEqual([['A', ['t2', 't3']]])
  expect(panelsAt(app, groupKey('local', a!.id))).toEqual(['session:2', 'session:3'])
})

it('gives back what the host did when a panel gets no window, by what the call did and not by what is drawn', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'A', sessions: [2] }, { do: 'group_make', name: 'B', sessions: [4] })
  const [a, b] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  const before = [app.host.has(), layout(app)]
  app.result.current.toast.close()
  floatQuietly.mockResolvedValueOnce(false)
  const failed = await app.arrange(
    { do: 'group_rename', group: a!.id, name: 'Other' },
    { do: 'group_add', group: a!.id, sessions: [3] },
    { do: 'group_make', name: 'C' },
    { do: 'group_remove', group: b!.id },
    { do: 'float', panel: paneId(file('/work/a.ts')) }
  )
  expect(textOf(failed)).toBe('Floti could not make a window for that panel. Nothing changed.')
  await waitFor(() => expect([app.host.has(), layout(app)]).toEqual(before))
  expect(bridge.invoked('groups:rename').map(({ name }) => name)).toEqual(['Other', 'A'])

  // Where the host does not take it back, the answer does not say that nothing changed.
  floatQuietly.mockImplementationOnce(async () => {
    bridge.answer('groups:rename', () => {
      throw new Error('No.')
    })
    return false
  })
  const half = await app.arrange({ do: 'group_rename', group: a!.id, name: 'Other' }, { do: 'float', panel: paneId(file('/work/a.ts')) })
  expect(textOf(half)).toContain('did not take back all')
})

it('judges a call by what the failed one before it left, where the host tells it late', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'A' }, { do: 'group_make', name: 'B' })
  const [a, b] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  app.host.late()
  const steps = [
    { do: 'group_rename', group: a!.id, name: 'Other' },
    { do: 'group_add', group: b!.id, sessions: [3] }
  ]
  floatQuietly.mockResolvedValueOnce(false)
  const failed = await app.arrange(...steps, { do: 'group_make', name: 'C' }, { do: 'float', panel: paneId(file('/work/a.ts')) })
  expect(textOf(failed)).toContain('Nothing changed.')
  await app.arrange(...steps)
  expect(app.host.has()).toEqual([
    ['Other', []],
    ['B', ['t3']]
  ])
})

it('undoes a rename whose list is drawn after the host answered', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'A' })
  const [a] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  app.host.late()
  await app.arrange({ do: 'group_rename', group: a!.id, name: 'Other' })
  expect(app.host.has()).toEqual([['Other', []]])
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toBe('Named A Other'))
  await undo(app)
  await waitFor(() => expect(app.host.has()).toEqual([['A', []]]))
})

it('has the panel of a file it opens show the file, and only once it is open', async () => {
  const app = await start()
  await app.arrange({ do: 'open', file: '/work/b.ts', root: '/work' }, { do: 'close', panel: 'nothing' })
  expect(showFile).not.toHaveBeenCalled()
  await app.arrange({ do: 'open', file: '/work/a.ts', root: '/work' })
  expect(showFile.mock.calls).toEqual([['local', '/work/a.ts']])
})

it('keeps what the user did while the call ran, and what they did after it', async () => {
  const app = await start()
  const b = paneId(file('/work/b.ts'))
  act(() => app.result.current.arrangements.commit((now) => openPanel(now, file('/work/b.ts'), { focus: false, keep: true, apart: true })))
  floatQuietly.mockImplementationOnce(async (_ids, commit) => {
    app.result.current.arrangements.commit((now) => closePanel(now, b))
    commit()
    return true
  })
  await app.arrange({ do: 'float', panel: paneId(file('/work/a.ts')) }, { do: 'group_make', name: 'A', sessions: [2] }, { do: 'open', session: 3, file: '/work/c.ts', root: '/work' })
  // Theirs since: the group has another name.
  const [group] = saidIn(await app.call('desktop_panels', {})).groups as Array<{ id: string }>
  await act(async () => app.result.current.groups.rename('local', group!.id, 'Mine'))
  await undo(app)
  await waitFor(() => expect(app.result.current.toast.toast?.error).toContain('What was changed since stays'))
  expect(panelsAt(app, 'session:1')).toEqual(['session:1', paneId(file('/work/a.ts'))])
  expect(app.window().all.get('session:1')!.arrangement.floating).toEqual([])
  expect(panelsAt(app, 'session:3')).toEqual(['session:3'])
  expect(app.host.has()).toEqual([['Mine', ['t2']]])
})

it('takes a change back though the user has brought another tab in front since', async () => {
  const app = await start()
  const [a, b] = [file('/work/a.ts'), file('/work/b.ts')]
  await app.arrange({ do: 'open', file: '/work/b.ts', root: '/work', into: paneId(a), ref: 'b' })
  act(() => app.result.current.arrangements.commit((now) => focusPanel(focusPanel(now, paneId(b)), paneId(a))))
  await undo(app)
  await waitFor(() => expect(app.result.current.toast.toast).toBeNull())
  expect(panelsAt(app, 'session:1')).toEqual(['session:1', paneId(a)])
})

it('says that something changed since, and leaves it, where the user did', async () => {
  const app = await start()
  await app.arrange({ do: 'close', panel: paneId(file('/work/a.ts')) })
  act(() => app.result.current.arrangements.commit((now) => openPanel(now, file('/work/b.ts'))))
  await undo(app)
  await waitFor(() => expect(app.result.current.toast.toast?.error).not.toBeNull())
  expect(app.result.current.toast.toast?.error).toContain('changed since')
  expect(panelsAt(app, 'session:1')).toEqual(['session:1', paneId(file('/work/b.ts'))])
  act(() => app.result.current.toast.close())
  expect(letGo).toHaveBeenCalledExactlyOnceWith(file('/work/a.ts'))
})

it('changes nothing when one step cannot be done, or the host refuses one', async () => {
  const app = await start()
  const before = layout(app)
  const steps = [
    { do: 'group_make', name: 'Release', sessions: [2] },
    { do: 'open', address: 'https://example.com' },
    { do: 'close', panel: paneId(file('/work/a.ts')) }
  ]
  const refused = await app.arrange(...steps, { do: 'zoom', panel: 'session:9' })
  expect(textOf(refused)).toMatch(/^Step 4 \(zoom\): .* Nothing changed\.$/)
  expect(refused.isError).toBe(true)
  expect([bridge.invoked('groups:add'), openPage.mock.calls]).toEqual([[], []])

  bridge.answer('groups:order', () => {
    throw new Error('The host said no.')
  })
  await app.arrange({ do: 'group_make', name: 'First' })
  const failed = await app.arrange(...steps, { do: 'group_make', name: 'Last', ref: 'last' }, { do: 'group_order', groups: ['last'] })
  expect(textOf(failed)).toBe('The host said no. Nothing changed.')
  expect(app.host.has().map(([name]) => name)).toEqual(['First'])
  expect(closePage).toHaveBeenCalledExactlyOnceWith(7)
  expect(layout(app)).toBe(before)
})

it('changes what is on show with show alone, once the user stops typing', async () => {
  const app = await start()
  await app.arrange({ do: 'group_make', name: 'Release', sessions: [2] }, { do: 'open', session: 3, file: '/work/c.ts', root: '/work' })
  expect(app.window().shown).toBe('session:1')
  expect([bridge.invoked('window:keysRest'), goTo.mock.calls]).toEqual([[], []])

  let rest: (rested: boolean) => void = () => undefined
  bridge.answer('window:keysRest', () => new Promise((resolve) => (rest = resolve)))
  const shown = app.arrange({ do: 'show', session: 3 })
  await waitFor(() => expect(bridge.invoked('window:keysRest')).toHaveLength(1))
  expect(app.window().shown).toBe('session:1')
  rest(true)
  await shown
  expect([app.window().shown, paneId(focusedPanel(app.window().all.get('session:3')!.arrangement)!)]).toEqual(['session:3', 'session:3'])
  expect(goTo).toHaveBeenCalledExactlyOnceWith(null)

  bridge.answer('window:keysRest', () => false)
  const refused = await app.arrange({ do: 'group_make', name: 'Late' }, { do: 'show', session: 1 })
  expect(textOf(refused)).toContain('kept typing')
  expect(app.window().shown).toBe('session:3')
  expect(app.host.has().map(([name]) => name)).toEqual(['Release'])
})

it('says how far a panel goes back and forward, goes there, and takes it back with one Undo', async () => {
  const app = await start()
  act(() => ['/work/one.md', '/work/two.md'].forEach((path) => app.result.current.arrangements.commit((now) => openPanel(now, file(path), { maker: sessionRef(1), focus: false }))))
  const panel = (id: string) => async () => saidIn(await app.call('desktop_panels', {})).arrangements[0]!.panels.find((each) => each.id === id)
  const [one, two] = ['/work/one.md', '/work/two.md'].map((path) => paneId(file(path))) as [string, string]
  expect(await panel(two)()).toMatchObject({ back: 1 })
  await app.arrange({ do: 'back', panel: two })
  expect(await panel(one)()).toMatchObject({ forward: 1 })
  await waitFor(() => expect(app.result.current.toast.toast?.detail).toBe('Went back from two.md'))
  await undo(app)
  expect(await panel(two)()).toMatchObject({ back: 1 })
})

it('answers where panels stand, and nothing of a conversation, a transcript or a page', async () => {
  const app = await start()
  const arranged = await app.arrange({ do: 'group_make', name: 'Release', sessions: [2, 3] }, { do: 'open', address: 'https://example.com/a', side: 'right' })
  const listed = await app.call('desktop_panels', {})
  expect(saidIn(listed).arrangements[0]!.panels).toEqual([
    { id: 'session:1', kind: 'session', title: 's1', session: 1, beside: expect.any(String), side: 'left', width: expect.any(Number), height: 1, kept: true, focused: true },
    expect.objectContaining({ id: paneId(file('/work/a.ts')), kind: 'file', path: '/work/a.ts' }),
    expect.objectContaining({ id: 'browser:7', kind: 'web page', address: 'https://example.com/a', beside: expect.any(String), side: 'right' })
  ])
  const id = panelsAt(app, 'session:1').length
  const plugin: PanelRef = { kind: 'plugin', plugin: 'board', tab: 'item', params: { key: 'secret' }, title: null }
  act(() => app.result.current.arrangements.commit((now) => openPanel(now, plugin, { focus: false, keep: true })))
  const pages: DesktopToolResult[] = []
  for (pageTitle of ['https://me:secret@example.com/a?token=abc#here', 'example.com/a?token=a b', 'Back to https://example.com/cb?token=abc now']) {
    pages.push(await app.call('desktop_panels', {}))
  }
  const withPlugin = saidIn(pages[0]!).arrangements[0]!.panels
  expect(withPlugin).toHaveLength(id + 1)
  expect(withPlugin.find(({ kind }) => kind === 'plugin')).toMatchObject({ id: 'plugin-page:1', title: 'Item' })
  expect(withPlugin.find(({ kind }) => kind === 'web page')).toMatchObject({ title: 'https://example.com/a' })
  expect(textOf(await app.arrange({ do: 'keep', panel: 'plugin-page:1' }))).toContain('plugin-page:1')
  const all = JSON.stringify([pages, arranged, listed, await app.call('desktop_panels', { session: 1 }), await app.call('desktop_panels', { group: (saidIn(listed).groups[0] as { id: string }).id })])
  // Its name may be what was first typed into it, and its record does not say so.
  expect(all).toContain('Session 3')
  for (const secret of [PROMPT, 'conversation-', 'secret', 'token', 't2"']) expect(all).not.toContain(secret)
  expect(textOf(await app.call('desktop_panels', { session: 9 }))).toContain('no session 9')
  expect(textOf(await app.call('desktop_panels', { group: 'x' }))).toContain('no group x')
})

it('calls a web page by its title, with no query of an address in it', () => {
  const titled = (title: string): string => plainTitle(title, 'http://localhost:3000/cb?code=1')
  expect(['Home', 'What is Node.js?', 'C# or F#?', 'localhost: start'].map(titled)).toEqual(['Home', 'What is Node.js?', 'C# or F#?', 'localhost: start'])
  expect(['localhost:3000/cb?code=a b', 'http://localhost:3000/cb?code=1'].map(titled)).toEqual(Array(2).fill('http://localhost:3000/cb'))
  // One that has loaded nothing yet is called by the address it was refused.
  expect(plainTitle('https://example.com/x?code=1', '')).toBe('https://example.com/x')
})

it('takes the steps that the host’s table names', () => {
  const { steps } = (desktopTable.tools.find(({ name }) => name === 'desktop_arrange')!.inputSchema as unknown as {
    properties: { steps: { maxItems: number; items: { properties: { do: { enum: string[] } } } } }
  }).properties
  expect(steps.items.properties.do.enum.toSorted()).toEqual(STEP_NAMES.toSorted())
  expect(steps.maxItems).toBe(STEPS_MAX)
})
