import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { useState } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { focusedPanel, openPanel, paneId, panelsOf, sessionRef, type PanelRef, type PaneRef, type SessionRecord } from '@floti/core/types'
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
import { STEP_NAMES, STEPS_MAX } from './steps'
import { useAgentArranging, useArrangingTools, type ArrangingDeps } from './useAgentArranging'

vi.mock('../bridge', () => import('../bridge.testkit'))

const PROMPT = 'delete the staging database'
/** Sessions 1 to 4, each with what its record holds of its conversation. */
const SESSIONS = [1, 2, 3, 4].map(
  (id) => ({ id, name: `s${String(id)}`, label: null, thread: `t${String(id)}`, parentId: null, claudeSessionId: `conversation-${String(id)}`, prompt: PROMPT }) as unknown as SessionRecord
)
const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })

/** The host's groups, kept as the host keeps them: it tells its lists before it answers. */
function playHost() {
  let next = 0
  let groups: Array<{ id: string; name: string; createdAt: string }> = []
  let panels: Array<{ group: string; panel: KeptPanel }> = []
  const tell = (): void => {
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
  bridge.answer('panels:remove', ({ panel }) => {
    panels = panels.filter((each) => each.panel.id !== panel)
    tell()
  })
  return {
    tell,
    has: () => groups.map(({ id, name }) => [name, panels.filter(({ group }) => group === id).map(({ panel }) => (panel.shows as { session: string }).session)] as const)
  }
}

const letGo = vi.fn()
const goTo = vi.fn()
const openPage = vi.fn(async ({ url }: { url?: string }) => ({ id: 7, url }) as BrowserState | null)
const closePage = vi.fn()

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
      onProblem: () => undefined
    })
    const toast = useAgentToast()
    const tools = useArrangingTools()
    const [closed, setClosed] = useState<readonly PanelRef[]>([])
    useAgentArranging(tools, {
      arrangements,
      groups,
      lists,
      closing: { letGo },
      browsers: { open: openPage, close: closePage, availability: { available: true } },
      windows: { floatQuietly: async (_ids, commit) => (commit(), true), inFrontNow: () => null, raise: goTo },
      facts: {
        sessionOf: (ref: { id: number }) => ({ name: `s${String(ref.id)}` }),
        projectOf: () => 'work',
        isUnsaved: () => false,
        changesOf: () => null,
        loosePathOf: () => null,
        hostName: (id: string) => id,
        pageOf: () => ({ title: 'A page', url: 'https://me:secret@example.com/a?token=abc#here', icon: null, sharedWith: null })
      } as unknown as PanelFacts,
      sessionOf: ({ id }) => SESSIONS.find((each) => each.id === id),
      lineOf: (on, id) => [sessionRef(id, on)],
      hasArtifact: () => false,
      settings: { browserReach: 'web', browserMcpLocalOnly: false },
      keyboardToPanel: () => goTo(null),
      raiseToast: toast.raise,
      setOpening: () => undefined,
      setClosed
    } satisfies ArrangingDeps)
    return { arrangements, toast, tools, closed }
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
    expect(app.result.current.toast.toast).toMatchObject({ title: 's1 arranged your panels', detail: 'Made the group Release · Moved s4 · Closed a.ts' })
  )

  await undo(app)
  await waitFor(() => expect(app.result.current.toast.toast).toBeNull())
  expect(app.host.has()).toEqual([])
  expect([...app.window().all.keys()]).toEqual(['session:1'])
  expect(layout(app)).toBe(before)
  // The file is there again, so nothing of it is let go.
  expect(letGo).not.toHaveBeenCalled()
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
  await waitFor(() => expect(app.host.has()).toEqual([['Last', ['t3']], ['A', ['t2']]]))
  await undo(app)
  await waitFor(() => expect(app.host.has().map(([name, sessions]) => [name, [...sessions].sort()])).toEqual([['A', ['t2', 't3']], ['B', ['t4']], ['C', []]]))
  expect(panelsAt(app, groupKey('local', a!.id))).toEqual(['session:2', 'session:3'])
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

it('answers where panels stand, and nothing of a conversation, a transcript or a page', async () => {
  const app = await start()
  const arranged = await app.arrange({ do: 'group_make', name: 'Release', sessions: [2] }, { do: 'open', address: 'https://example.com/a', side: 'right' })
  const listed = await app.call('desktop_panels', {})
  expect(saidIn(listed).arrangements[0]!.panels).toEqual([
    { id: 'session:1', kind: 'session', title: 's1', session: 1, beside: expect.any(String), side: 'left', width: expect.any(Number), height: 1, kept: true, focused: true },
    expect.objectContaining({ id: paneId(file('/work/a.ts')), kind: 'file', path: '/work/a.ts' }),
    expect.objectContaining({ id: 'browser:7', kind: 'web page', address: 'https://example.com/a', beside: expect.any(String), side: 'right' })
  ])
  const all = JSON.stringify([arranged, listed, await app.call('desktop_panels', { session: 1 }), await app.call('desktop_panels', { group: (saidIn(listed).groups[0] as { id: string }).id })])
  for (const secret of [PROMPT, 'conversation-', 'secret', 'token', 't2"']) expect(all).not.toContain(secret)
  expect(textOf(await app.call('desktop_panels', { session: 9 }))).toContain('no session 9')
  expect(textOf(await app.call('desktop_panels', { group: 'x' }))).toContain('no group x')
})

it('takes the steps that the host’s table names', () => {
  const { steps } = (desktopTable.tools.find(({ name }) => name === 'desktop_arrange')!.inputSchema as unknown as {
    properties: { steps: { maxItems: number; items: { properties: { do: { enum: string[] } } } } }
  }).properties
  expect(steps.items.properties.do.enum.toSorted()).toEqual(STEP_NAMES.toSorted())
  expect(steps.maxItems).toBe(STEPS_MAX)
})
