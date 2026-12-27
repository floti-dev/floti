import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DEFAULT_SETTINGS, LOCAL_HOST_KEY, sessionRef, type PaneRef, type SessionRecord } from '@floti/core/types'
import { FakeConnection, fakeReach, reconnectingReach } from '../../../../test/fake-connection'
import { CLAUDE_CODE_BACKEND } from '../../../shared/host/backend'
import type * as P from '../../../shared/host/protocol'
import type { RemoteHostStates } from '../../../shared/ipc'
import { bridge } from './bridge.testkit'
import { createHostBridges } from './host/hostBridges'
import type { PageLink } from './host/link'
import { createRemoteHosts, type RemoteHostsDeps } from './host/remoteHosts'
import {
  keepRemotePanel,
  useCarriedSessions,
  useSessionConfirm,
  type RemotePanelsView
} from './hostPanels'
import { releaseTerminal } from './terminals'

/**
 * A session's panel on build-box, a host on another computer, as the window
 * keeps it: the end question naming build-box, a closed panel, and the panel
 * across build-box's connection dropping and coming back. The window's
 * bridges, its view of remote hosts and build-box's sessions adapter are the
 * real ones; build-box is a fake connection behind a link the test drops.
 */

vi.mock('./terminals', () => ({ releaseTerminal: vi.fn() }))

const BUILD = 'h-build'

const row = (overrides: Partial<P.SessionRecord> = {}): P.SessionRecord => ({
  id: 7,
  name: 'deploy',
  label: null,
  cwd: '/srv/app',
  branch: 'main',
  projectPath: '/srv/app',
  profileId: null,
  argv: ['claude', '-n', 'deploy'],
  conversationId: 'c0ffee00-0000-4000-8000-000000000007',
  backend: CLAUDE_CODE_BACKEND,
  status: 'running',
  startedAt: '2026-11-03T09:00:00.000Z',
  endedAt: null,
  durationMs: null,
  exitCode: null,
  ...overrides
})

/** build-box, listing `rows` as its sessions. */
const buildBox = (rows: P.SessionRecord[]): FakeConnection => new FakeConnection().answer('session:list', () => rows)

/** Lets every promise already settled run its callbacks, inside React's act. */
async function settle(): Promise<void> {
  await act(async () => {
    for (let i = 0; i < 30; i++) await Promise.resolve()
  })
}

/**
 * This PC and build-box, as the window reaches them: one bridge per host
 * (`createHostBridges`), and the window's view of build-box over the link its
 * bridge holds (`createRemoteHosts`), with main played by the test.
 */
function world(first: FakeConnection) {
  bridge.reset()
  bridge.answer('ownSettings:read', () => DEFAULT_SETTINGS)
  const here = new FakeConnection().answer('session:list', () => [])
  const link = reconnectingReach(first)
  const bridges = createHostBridges({
    own: bridge,
    localLink: fakeReach(here) as unknown as PageLink,
    remoteLink: (id) => {
      if (id !== BUILD) throw new Error(`no host ${id} in this test`)
      return link as unknown as PageLink
    },
    front: { focused: () => true, onChange: () => undefined },
    storage: null,
    nameOf: (id) => (id === BUILD ? 'build-box' : id),
    log: () => undefined
  })
  let changed: (states: RemoteHostStates) => void = () => undefined
  const remote = createRemoteHosts({
    bridge: {
      invoke: (() => Promise.resolve({})) as unknown as RemoteHostsDeps['bridge']['invoke'],
      send: () => undefined,
      on: ((channel: string, listener: (states: RemoteHostStates) => void) => {
        if (channel === 'remoteHosts:changed') changed = listener
        return () => undefined
      }) as RemoteHostsDeps['bridge']['on']
    },
    pageLink: (id) => bridges.hostBridge(id).link,
    log: () => undefined
  })
  remote.subscribe(() => undefined)
  const build = bridges.bridgeFor(BUILD)
  bridges.hostBridge(BUILD).sessions.draw(7, true)
  /** What build-box's terminals drew in this window, and the sessions it said ended. */
  const drawn: Array<{ id: number; data: string }> = []
  const exits: SessionRecord[] = []
  build.on('session:data', (payload) => drawn.push(payload))
  build.on('session:exit', (record) => exits.push(record))
  /** What the window tells each host's connection to carry, as App does. */
  const shown: Array<{ host: string; ids: readonly number[] }> = []
  const show = (ids: readonly number[], host: string): void => {
    shown.push({ host, ids })
    bridges.hostBridge(host).sessions.show(ids)
  }
  return {
    bridges,
    build,
    remote,
    link,
    here,
    drawn,
    exits,
    shown,
    show,
    tell: (states: RemoteHostStates) => changed(states),
    /** build-box's sessions, as the window lists them over its bridge. */
    listed: () => build.invoke('session:list')
  }
}

/** The window's knowledge of build-box for deciding whether its panels stay. */
const viewOf = (sessions: readonly SessionRecord[], listed = [BUILD]): RemotePanelsView => ({
  settingsLoaded: true,
  listed,
  byHost: new Map([[BUILD, { discovery: null, sessions, listed: true }]]),
  artifact: () => null,
  pluginTab: () => null
})

const NONE: readonly PaneRef[] = []

beforeEach(() => {
  bridge.reset()
  vi.mocked(releaseTerminal).mockClear()
})

it('keeps the terminal of a session that ended for as long as its panel is held, and carries none for it', () => {
  const show = vi.fn()
  const [both, connected] = [[sessionRef(1), sessionRef(2)], [] as string[]]
  const { rerender } = renderHook(({ live, ended }) => useCarriedSessions(live, ended, connected, show), {
    initialProps: { live: both as readonly PaneRef[], ended: [sessionRef(1)] as readonly PaneRef[] }
  })
  rerender({ live: NONE, ended: [sessionRef(1)] })
  expect(releaseTerminal).toHaveBeenCalledExactlyOnceWith(2, LOCAL_HOST_KEY)
  expect(show).toHaveBeenLastCalledWith([], LOCAL_HOST_KEY)
  rerender({ live: NONE, ended: NONE })
  expect(releaseTerminal).toHaveBeenLastCalledWith(1, LOCAL_HOST_KEY)
})

describe('a build-box session’s panel', () => {
  it('asks first naming build-box when it is to end; closing its panel ends nothing, and showing it again brings it back', async () => {
    const first = buildBox([row()])
    const w = world(first)
    w.tell({ [BUILD]: { state: 'connected' } })
    await settle()
    const connected = [BUILD]
    const shownTabs = renderHook(({ at }) => useCarriedSessions(at, NONE, connected, w.show), {
      initialProps: { at: [sessionRef(7, BUILD)] }
    })
    await settle()
    expect(first.streamsFor('session:data', 7)).toHaveLength(1)

    // The window answers every host's question on that host's bridge.
    const confirm = renderHook(() =>
      useSessionConfirm({
        each: (listener) => w.bridges.each((each) => listener(each.host, each.desktop)),
        bridgeFor: (host) => w.bridges.bridgeFor(host)
      })
    )

    // Ending it: build-box's adapter asks in the window before anything ends.
    let closing: Promise<{ closed: boolean }> = Promise.resolve({ closed: true })
    await act(async () => {
      closing = w.build.invoke('session:close', { id: 7 })
    })
    await settle()
    expect(confirm.result.current.ask?.host).toBe(BUILD)
    expect(confirm.result.current.ask?.request).toMatchObject({
      kind: 'close-session',
      message: '“deploy” is still running on build-box.',
      folder: '/srv/app',
      sessionNames: ['deploy']
    })
    // Declined: the session runs on and the panel stays.
    act(() => confirm.result.current.answer(false))
    await expect(closing).resolves.toEqual({ closed: false })
    expect(confirm.result.current.ask).toBeNull()
    expect(first.payloads('session:close')).toEqual([])
    expect(w.here.payloads('session:close')).toEqual([])

    // Closing its panel ends nothing and asks nothing: its stream and its terminal are let go.
    shownTabs.rerender({ at: [] })
    await settle()
    expect(releaseTerminal).toHaveBeenCalledExactlyOnceWith(7, BUILD)
    expect(first.streamsFor('session:data', 7)[0]?.closed).toBe(true)
    expect(first.payloads('session:close')).toEqual([])
    expect(confirm.result.current.ask).toBeNull()
    expect(w.exits).toEqual([])
    expect(w.remote.get()[BUILD]?.sessions.map((session) => session.key)).toEqual([`${BUILD}:7`])
    // Its panel is kept while build-box lists it: nothing closes it behind the user's back.
    expect(keepRemotePanel(sessionRef(7, BUILD), viewOf(await w.listed()))).toBe(true)

    // Shown again, it is on a new stream that starts with its screen as it is.
    shownTabs.rerender({ at: [sessionRef(7, BUILD)] })
    await settle()
    expect(w.shown.at(-1)).toEqual({ host: BUILD, ids: [7] })
    const reopened = first.streamsFor('session:data', 7)
    expect(reopened).toHaveLength(2)
    reopened[1]!.send('\x1b[H\x1b[2Jdeploy as it is')
    expect(w.drawn.at(-1)).toEqual({ id: 7, data: '\x1b[H\x1b[2Jdeploy as it is' })
    // None of it reached this PC's host.
    expect(w.here.payloads('session:close')).toEqual([])
    expect(w.shown.every((each) => each.host === BUILD)).toBe(true)
  })

  it('S18: keeps its panel while build-box’s connection is down, ends nothing there, and reattaches by itself once it is back', async () => {
    const first = buildBox([row()])
    const w = world(first)
    w.tell({ [BUILD]: { state: 'connected' } })
    await settle()
    const held = [sessionRef(7, BUILD)]
    const shownTabs = renderHook(({ connected }) => useCarriedSessions(held, NONE, connected, w.show), {
      initialProps: { connected: [BUILD] as readonly string[] }
    })
    await settle()
    expect(w.shown).toEqual([{ host: BUILD, ids: [7] }])
    const before = first.streamsFor('session:data', 7)
    expect(before).toHaveLength(1)
    before[0]!.send('tick 11')
    expect(w.drawn).toEqual([{ id: 7, data: 'tick 11' }])

    // build-box's ssh ends: main says it is retrying, and the window's connection ends with it.
    w.link.lose({ planned: false, restarts: false })
    w.tell({ [BUILD]: { state: 'retrying' } })
    shownTabs.rerender({ connected: [] })
    await settle()

    // Nothing ended, here or there, and the panel stays with what it last drew.
    expect(w.exits).toEqual([])
    expect(first.payloads('session:close')).toEqual([])
    const whileDown = await w.listed()
    expect(whileDown.map((record) => [record.id, record.status])).toEqual([[7, 'running']])
    expect(keepRemotePanel(sessionRef(7, BUILD), viewOf(whileDown))).toBe(true)
    expect(w.remote.get()[BUILD]?.connection).toEqual({ state: 'retrying' })
    expect(w.remote.get()[BUILD]?.sessions.map((session) => session.key)).toEqual([`${BUILD}:7`])
    expect(w.drawn).toEqual([{ id: 7, data: 'tick 11' }])
    // Keys pressed meanwhile reach no session.
    w.build.send('session:input', { id: 7, data: 'y\r' })
    expect(before[0]!.text()).toBe('')
    // Nothing more is asked of the host while it is away.
    expect(w.shown).toHaveLength(1)

    // Main reaches build-box again: the window connects again and the panel takes up where the session is now.
    const second = buildBox([row()])
    w.tell({ [BUILD]: { state: 'connected' } })
    await w.link.reconnect(second)
    shownTabs.rerender({ connected: [BUILD] })
    await settle()

    expect(w.shown.at(-1)).toEqual({ host: BUILD, ids: [7] })
    const after = second.streamsFor('session:data', 7)
    expect(after).toHaveLength(1)
    // The host's redraw draws the screen as it is now, written while the window was away included.
    after[0]!.send('\x1bcdeploying…\r\ntick 40')
    expect(w.drawn.at(-1)).toEqual({ id: 7, data: '\x1bcdeploying…\r\ntick 40' })
    // And it takes input again by itself.
    w.build.send('session:input', { id: 7, data: 'carry on\r' })
    expect(after[0]!.text()).toBe('carry on\r')
    expect(w.exits).toEqual([])
    expect(second.payloads('session:close')).toEqual([])
    expect(w.remote.get()[BUILD]?.connection).toEqual({ state: 'connected' })
    // This PC's host carried none of it.
    expect(w.here.streamsFor('session:data', 7)).toEqual([])
  })

  it('goes once build-box is removed from this device or its own list no longer has the session, and is kept before either is known', () => {
    const ref = sessionRef(7, BUILD)
    const running = [{ ...row(), status: 'running' } as unknown as SessionRecord]
    expect(keepRemotePanel(ref, viewOf(running))).toBe(true)
    expect(keepRemotePanel(ref, viewOf([]))).toBe(false)
    expect(keepRemotePanel(ref, viewOf(running, []))).toBe(false)
    expect(keepRemotePanel(ref, { ...viewOf([]), settingsLoaded: false })).toBe(true)
    expect(keepRemotePanel(ref, { ...viewOf([]), byHost: new Map() })).toBe(true)
    // This PC's panels are not this function's to decide.
    expect(keepRemotePanel(sessionRef(7), viewOf([]))).toBeUndefined()
  })
})

describe('a build-box agent’s page', () => {
  it('stays while build-box is listed on this device, and goes once it is removed', () => {
    const pages: PaneRef[] = [
      { kind: 'agent', name: 'reviewer', host: BUILD },
      { kind: 'agent-draft', id: 1, copyOf: null, host: BUILD }
    ]
    for (const ref of pages) {
      expect(keepRemotePanel(ref, viewOf([]))).toBe(true)
      expect(keepRemotePanel(ref, { ...viewOf([], []), settingsLoaded: false })).toBe(true)
      expect(keepRemotePanel(ref, viewOf([], []))).toBe(false)
    }
    expect(keepRemotePanel({ kind: 'agent', name: 'reviewer' }, viewOf([], []))).toBeUndefined()
  })
})

describe('an artifact’s panel of build-box', () => {
  it('stays until build-box says it keeps the artifact no longer', () => {
    const ref: PaneRef = { kind: 'artifact', artifact: 'ab12', host: BUILD }
    expect(keepRemotePanel(ref, viewOf([]))).toBe(true)
    expect(keepRemotePanel(ref, { ...viewOf([]), artifact: (host, id) => host === BUILD && id === 'ab12' })).toBe(true)
    expect(keepRemotePanel(ref, { ...viewOf([]), artifact: () => false })).toBe(false)
    expect(keepRemotePanel(ref, viewOf([], []))).toBe(false)
  })
})
