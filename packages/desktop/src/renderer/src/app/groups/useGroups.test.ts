import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import {
  arrangementOf,
  marksOf,
  openPanel,
  paneId,
  panelsOf,
  placePanel,
  sessionRef,
  toSavedArrangement,
  type Arrangement,
  type PaneRef,
  type SessionRecord
} from '@floti/core/types'
import type { KeptPanel, PanelShows, PlainTerminal } from '../../../../shared/host/protocol'
import { bridge } from '../bridge.testkit'
import { SAVE_PANES_MS, useArrangements } from '../useArrangements'
import type { HostFacts } from './listed'
import { useGroupLists, useGroups } from './useGroups'

vi.mock('../bridge', () => import('../bridge.testkit'))

const row = (id: number, thread: string, parentId: number | null = null): SessionRecord => ({ id, thread, parentId }) as SessionRecord
const SHELL = { id: 7, startedAtMs: 70, folder: '/work' } as PlainTerminal
const SHELL_PANEL = { kind: 'terminal', id: 40, path: '/work', pterm: 7, startedAtMs: 70 } as const
const panel = (id: number, shows: PanelShows, session: number | null = null): KeptPanel => ({
  id,
  shows,
  maker: null,
  kept: true,
  openedAt: '',
  session: session === null ? null : { id: session, name: '', conversationId: `c${String(session)}`, backend: 'codex' }
})
const LISTED = [
  panel(1, { kind: 'session', session: 'a' }, 1),
  panel(2, { kind: 'session', session: 'b' }, 2),
  panel(3, { kind: 'terminal', id: 7, startedAtMs: 70 })
]

/** Sessions 1 and 2, a child of 1 and a terminal, in places none of them opens in by itself. */
const LEFT: Arrangement = (() => {
  const opened = [sessionRef(2), sessionRef(3), SHELL_PANEL].reduce<Arrangement>(
    (now, ref) => openPanel(now, ref, { maker: ref.id === 3 ? sessionRef(1) : null, keep: true }),
    arrangementOf(sessionRef(1))
  )
  const moved = placePanel(opened, SHELL_PANEL, 'session:1', 'top')
  const listed = ['session:1', 'session:2', paneId(SHELL_PANEL)].map((id) => [id, { ...marksOf(moved, id), listed: true }] as const)
  return { ...moved, marks: { ...moved.marks, ...Object.fromEntries(listed) } }
})()

interface Told {
  sessions?: SessionRecord[]
  terminals?: PlainTerminal[]
  /** What a crash took and the restore offer has. */
  lost?: number[]
}

/** The window as it starts over the group left on show, wired as App wires it. */
function start(first: Told) {
  const useWindow = ({ sessions, terminals, lost = [] }: Told) => {
    const lists = useGroupLists(['local'])
    const arrangements = useArrangements({
      exists: (ref: PaneRef) =>
        ref.kind === 'session'
          ? sessions === undefined || sessions.some(({ id }) => id === ref.id)
          : ref.kind !== 'terminal' || terminals === undefined || terminals.some(({ id }) => id === ref.pterm),
      mayReturn: (ref) => ref.kind === 'session' && lost.includes(ref.id),
      hasGroup: lists.has,
      hasTold: ({ group }) => sessions !== undefined && (group === undefined || (terminals !== undefined && lists.known.has('local'))),
      ownerOf: ({ id }) => `c${String(id)}`,
      sessionOf: () => null,
      earlier: { saved: null, ownerOf: () => null }
    })
    const { inside } = useGroups({
      lists,
      hasTold: () => sessions !== undefined && terminals !== undefined,
      factsOf: (host): HostFacts => ({
        host,
        sessions: sessions ?? [],
        terminals: terminals ?? [],
        awaited: lost.map((id) => ({ id, conversationId: `c${String(id)}` })),
        rootOf: () => '/work',
        terminalId: () => 40
      }),
      arrangements,
      sessionNames: () => [],
      nameOf: () => '',
      onProblem: () => undefined
    })
    return { ...arrangements, inside }
  }
  return renderHook(useWindow, { initialProps: first })
}

const tellGroup = (panels = LISTED): void =>
  act(() => {
    bridge.emit('groups:list', { groups: [{ id: 'g', name: 'Release', createdAt: '' }] })
    bridge.emit('panels:list', { owners: [{ owner: { kind: 'group', group: 'g' }, panels }] })
  })
const layoutOf = (arrangement: Arrangement): unknown => toSavedArrangement(arrangement)
/** The layout as it was left, with each session under its new number. */
const renamedTo = (pairs: Record<number, number>): unknown =>
  JSON.parse(
    JSON.stringify(layoutOf(LEFT))
      .replace(/"session:(\d+)"/g, (_, id: string) => `"session:${String(pairs[Number(id)])}"`)
      .replace(/"kind":"session","id":(\d+)/g, (_, id: string) => `"kind":"session","id":${String(pairs[Number(id)])}`)
  )
const saved = (): unknown[] => bridge.invoked('ownArrangements:write').map(({ layout }) => layout)

beforeEach(() => {
  bridge.reset()
  bridge.answer('ownArrangements:read', () => ({ kept: [{ host: 'local', owner: 'group:g', layout: toSavedArrangement(LEFT) }], tabsBroughtOver: true }))
  bridge.answer('ownArrangements:write', () => undefined)
  bridge.answer('ownArrangements:remove', () => undefined)
  bridge.answer('panels:remove', () => undefined)
  bridge.answer('panels:add', () => panel(9, { kind: 'file', path: '/x' }))
})
afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

const ALL = { sessions: [row(1, 'a'), row(2, 'b'), row(3, 'c', 1)], terminals: [SHELL] }

it.each<[string, Told]>([
  ['sessions', { terminals: ALL.terminals }],
  ['terminals', { sessions: ALL.sessions }],
  ['sessions and terminals', {}]
])('leaves a group as it was when its panels are told before the %s', async (_, first) => {
  const { result, rerender } = start(first)
  await waitFor(() => expect(result.current.group).toBe('g'))
  tellGroup()
  expect(layoutOf(result.current.onShow)).toEqual(layoutOf(LEFT))
  rerender(ALL)
  expect(layoutOf(result.current.onShow)).toEqual(layoutOf(LEFT))
  expect(bridge.invoked('panels:remove')).toEqual([])
})

it('leaves a group as it was when its panels are told last', async () => {
  const { result } = start(ALL)
  await waitFor(() => expect(result.current.group).toBe('g'))
  tellGroup()
  expect(layoutOf(result.current.onShow)).toEqual(layoutOf(LEFT))
})

it('keeps the places of what a crash took until the restore, which puts each session where it was', async () => {
  const { result, rerender } = start({ sessions: [], terminals: [SHELL], lost: [1, 2, 3] })
  await waitFor(() => expect(result.current.group).toBe('g'))
  tellGroup()
  expect(layoutOf(result.current.onShow)).toEqual(layoutOf(LEFT))

  // The host lists what came back before it answers the restore.
  const back = [row(11, 'a'), row(12, 'b'), row(13, 'c', 11)]
  rerender({ sessions: back, terminals: [SHELL], lost: [1, 2, 3] })
  expect(layoutOf(result.current.onShow)).toEqual(layoutOf(LEFT))

  const pairs = { 1: 11, 2: 12, 3: 13 }
  act(() => {
    result.current.replace(new Map(Object.entries(pairs).map(([from, to]) => [Number(from), to])), 'local')
    rerender({ sessions: back, terminals: [SHELL] })
  })
  expect(layoutOf(result.current.onShow)).toEqual(renamedTo(pairs))
  expect(bridge.invoked('panels:remove')).toEqual([])
})

it('puts them back too when the host lists them only with its answer, and the restore page closes with it', async () => {
  const { result, rerender } = start({ sessions: [], terminals: [SHELL], lost: [1, 2, 3] })
  await waitFor(() => expect(result.current.group).toBe('g'))
  tellGroup()
  const pairs = { 1: 11, 2: 12, 3: 13 }
  act(() => {
    result.current.replace(new Map(Object.entries(pairs).map(([from, to]) => [Number(from), to])), 'local')
    result.current.change((window) => ({ ...window, page: null }))
    rerender({ sessions: [row(11, 'a'), row(12, 'b'), row(13, 'c', 11)], terminals: [SHELL] })
  })
  expect(layoutOf(result.current.onShow)).toEqual(renamedTo(pairs))
})

it('closes what did not come back once the restore is answered', async () => {
  const { result, rerender } = start({ sessions: [], terminals: [SHELL], lost: [1, 2, 3] })
  await waitFor(() => expect(result.current.group).toBe('g'))
  tellGroup()
  act(() => {
    result.current.replace(new Map([[1, 11]]), 'local')
    rerender({ sessions: [row(11, 'a')], terminals: [SHELL] })
  })
  expect(panelsOf(result.current.onShow).map(paneId).sort()).toEqual(['session:11', paneId(SHELL_PANEL)].sort())
})

it('saves nothing of a group until its host has told its sessions, terminals and panels', async () => {
  const { result, rerender } = start({ sessions: ALL.sessions })
  await waitFor(() => expect(result.current.group).toBe('g'))
  vi.useFakeTimers()
  const settle = (): void => act(() => void vi.advanceTimersByTime(SAVE_PANES_MS))
  act(() => result.current.open({ kind: 'file', root: '/work', path: '/work/a.ts' }, { host: 'local' }))
  settle()
  rerender(ALL)
  settle()
  expect(saved()).toEqual([])
  tellGroup()
  settle()
  expect(saved()).toEqual([layoutOf(result.current.onShow)])
})

it('has the sessions of a group that ended to resume, but for what the restore offer has', async () => {
  const { result, rerender } = start({ sessions: [row(1, 'a')], terminals: [SHELL] })
  await act(async () => undefined)
  tellGroup()
  expect(result.current.inside('local', 'g')).toMatchObject({
    sessions: ['session:1'],
    panels: 2,
    ended: [{ panel: 2, id: 2, conversation: 'c2', backend: 'codex' }]
  })
  expect(panelsOf(result.current.inside('local', 'g').arrangement)).toHaveLength(2)
  rerender({ sessions: [row(1, 'a')], terminals: [SHELL], lost: [2] })
  expect(result.current.inside('local', 'g').ended).toEqual([])
})

it('forgets the arrangement of a group its host has no more', async () => {
  const { result } = start(ALL)
  await waitFor(() => expect(result.current.group).toBe('g'))
  act(() => bridge.emit('groups:list', { groups: [] }))
  expect(result.current.shown).toBeNull()
  expect(bridge.invoked('ownArrangements:remove')).toEqual([{ host: 'local', owner: 'group:g' }])
})

it('knows a computer’s groups by what it last told while it is away', () => {
  const { result, rerender } = renderHook(({ hosts }) => useGroupLists(hosts), { initialProps: { hosts: ['local'] } })
  tellGroup()
  rerender({ hosts: [] })
  expect(result.current.of.has('local')).toBe(false)
  expect(result.current.known.get('local')?.groups.map(({ name }) => name)).toEqual(['Release'])
})
