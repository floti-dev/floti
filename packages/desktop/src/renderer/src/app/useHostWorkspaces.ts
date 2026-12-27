import { useCallback, useEffect, useRef, useState } from 'react'
import type { AppSettings, DiscoveryResult, SessionActivityState, SessionRecord, SettingsPatch } from '@floti/core'
import { isCommandChild, isProjectPinned, withListed, withProjectPinned } from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor } from './bridge'
import { readable } from './errors'

/**
 * What the window knows of each host on another computer: its workspaces and
 * projects, its pinned projects and its sessions, each read through that
 * host's own bridge (`bridgeFor`) and never through this PC's.
 *
 * - A host is read once the window is connected to it, and again each time it
 *   is connected again. While it is not, what was last read stays, for the
 *   sidebar to list dimmed: its sessions are still running there.
 * - A pin is that host's: it is written through its own bridge, whose router
 *   carries only that host's half of the settings.
 * - Its settings, as its bridge answers them (this device's own with that
 *   host's laid over), are kept while the window is connected to it and
 *   forgotten when it is not: Settings shows a host it cannot read as Unknown,
 *   never as what it last said or as defaults.
 * - Nothing here ends a session, on any host.
 */
export interface HostWorkspace {
  discovery: DiscoveryResult | null
  scanning: boolean
  /** Why its folders could not be read, until a read succeeds. */
  scanError: string | undefined
  pinnedProjects: readonly string[]
  /** Its settings, with this device's own laid under; null while the window is not connected to it or has not read them. */
  settings: AppSettings | null
  /** Its sessions, as it listed them last, with those this window started there since. */
  sessions: readonly SessionRecord[]
  /** What each of its running sessions is doing, by its row id there. */
  activity: ReadonlyMap<number, SessionActivityState>
  /** Whether it has listed its sessions yet: until then, a saved panel is not a session that has gone. */
  listed: boolean
  /** Why its last listing of its sessions failed, until one succeeds or `relist` asks again. */
  listError: string | undefined
}

export interface HostWorkspaces {
  /** Each host on another computer read so far, by id. */
  byHost: ReadonlyMap<string, HostWorkspace>
  rescan: (host: string) => void
  /** Lists its sessions again: Try again, after a listing failed. */
  relist: (host: string) => void
  togglePin: (host: string, path: string) => void
  /** Writes settings that host keeps, through its own bridge; resolves with why it refused, or null. */
  writeSettings: (host: string, patch: SettingsPatch) => Promise<string | null>
  /** A session this window started or renamed there, as the host answered; before it lists it. */
  adopt: (host: string, record: SessionRecord) => void
  /** A session whose panel closed after it ended there. */
  forget: (host: string, id: number) => void
}

const EMPTY: HostWorkspace = {
  discovery: null,
  scanning: false,
  scanError: undefined,
  pinnedProjects: [],
  settings: null,
  sessions: [],
  activity: new Map(),
  listed: false,
  listError: undefined
}

/**
 * @param hosts every host on another computer the window lists, by id.
 * @param connected those the window is connected to now.
 * @param bridges each host's bridge; `bridgeFor` outside a test.
 */
export function useHostWorkspaces(
  hosts: readonly string[],
  connected: readonly string[],
  bridges: (host: string) => DesktopBridge = bridgeFor
): HostWorkspaces {
  const [byHost, setByHost] = useState<ReadonlyMap<string, HostWorkspace>>(new Map())
  const bridgesRef = useRef(bridges)
  useEffect(() => {
    bridgesRef.current = bridges
  }, [bridges])

  // What each host has said so far, held here as well as in state: a push is
  // judged against it when it arrives, never inside a state updater, which
  // React runs when it gets to it.
  const held = useRef<ReadonlyMap<string, HostWorkspace>>(new Map())
  const patch = useCallback((host: string, change: (current: HostWorkspace) => HostWorkspace) => {
    held.current = new Map(held.current).set(host, change(held.current.get(host) ?? EMPTY))
    setByHost(held.current)
  }, [])

  const relist = useCallback(
    (host: string) => {
      void bridgesRef.current(host)
        .invoke('session:list')
        .then(
          (rows) => patch(host, (current) => ({ ...current, sessions: rows, listed: true, listError: undefined })),
          // Not listed: a host that cannot be reached has not said there are none.
          // Why is kept, so the sidebar says Unknown rather than loading for ever.
          (error: unknown) => patch(host, (current) => ({ ...current, listError: readable(error) }))
        )
    },
    [patch]
  )
  const relistNow = useCallback(
    (host: string) => {
      patch(host, (current) => ({ ...current, listError: undefined }))
      relist(host)
    },
    [patch, relist]
  )

  // A running child's report and a running session's title are listed with its
  // row and change with what its agent does, which the host's activity moves
  // for. Only those are taken, so a session this window adopted before the host
  // listed it stays.
  const refreshListed = useCallback(
    (host: string) => {
      void bridgesRef.current(host)
        .invoke('session:list')
        .then(
          (rows) =>
            patch(host, (current) => {
              const reported = withListed(current.sessions, rows)
              return reported === null ? current : { ...current, sessions: reported }
            }),
          () => undefined
        )
    },
    [patch]
  )
  const heldRef = useRef(byHost)
  useEffect(() => {
    heldRef.current = byHost
  }, [byHost])

  const rescan = useCallback(
    (host: string) => {
      patch(host, (current) => ({ ...current, scanning: true }))
      void bridgesRef.current(host)
        .invoke('discovery:scan', { includeGit: true })
        .then(
          (discovery) => patch(host, (current) => ({ ...current, discovery, scanning: false, scanError: undefined })),
          (error: unknown) => patch(host, (current) => ({ ...current, scanning: false, scanError: readable(error) }))
        )
    },
    [patch]
  )

  // What each listed host pushes, heard for as long as it is listed.
  const hostsKey = hosts.join('\n')
  useEffect(() => {
    if (hostsKey === '') return undefined
    const offs = hostsKey.split('\n').flatMap((host) => {
      const bridge = bridgesRef.current(host)
      return [
        bridge.on('discovery:updated', (discovery) =>
          patch(host, (current) => ({ ...current, discovery, scanError: undefined }))
        ),
        bridge.on('scan:status', (status) =>
          patch(host, (current) => ({
            ...current,
            scanning: status.running,
            ...(status.error === undefined ? {} : { scanError: status.error })
          }))
        ),
        bridge.on('settings:changed', (settings) =>
          patch(host, (current) => ({ ...current, pinnedProjects: settings.pinnedProjects, settings }))
        ),
        bridge.on('session:exit', (record) =>
          patch(host, (current) => ({
            ...current,
            // A command that exited before the window heard of it is added ended: the host lists running sessions only.
            sessions: current.sessions.some((session) => session.id === record.id)
              ? current.sessions.map((session) => (session.id === record.id ? record : session))
              : isCommandChild(record)
                ? [...current.sessions, record]
                : current.sessions
          }))
        ),
        bridge.on('session:activity', (states) => {
          const known = new Set((held.current.get(host)?.sessions ?? []).map((session) => session.id))
          const unknown = states.some((state) => !known.has(state.id))
          patch(host, (current) => ({ ...current, activity: new Map(states.map((state) => [state.id, state])) }))
          // A session started elsewhere, such as from another device: listed again.
          if (unknown) relist(host)
          else if (heldRef.current.get(host)?.sessions.some((session) => session.status === 'running')) {
            refreshListed(host)
          }
        })
      ]
    })
    return () => {
      for (const off of offs) off()
    }
  }, [hostsKey, patch, relist, refreshListed])

  // Read afresh each time the window is connected to a host again.
  const connectedKey = connected.join('\n')
  const read = useRef(new Set<string>())
  useEffect(() => {
    const now = new Set(connectedKey === '' ? [] : connectedKey.split('\n'))
    // A host the window is no longer connected to: what it said is not what it holds now.
    for (const host of read.current) {
      if (!now.has(host)) patch(host, (current) => ({ ...current, settings: null }))
    }
    for (const host of now) {
      if (read.current.has(host)) continue
      const bridge = bridgesRef.current(host)
      void bridge.invoke('settings:read').then(
        (settings) => patch(host, (current) => ({ ...current, pinnedProjects: settings.pinnedProjects, settings })),
        () => undefined
      )
      void bridge.invoke('discovery:cached').then(
        (cached) => {
          if (cached.length === 0) return
          patch(host, (current) =>
            current.discovery !== null
              ? current
              : {
                  ...current,
                  discovery: {
                    roots: [],
                    workspaces: cached
                      .filter((project) => project.kind === 'workspace')
                      .map((project) => ({
                        path: project.path,
                        name: project.name,
                        template: project.template,
                        version: null,
                        repoPaths: cached.filter((each) => each.workspacePath === project.path).map((each) => each.path)
                      })),
                    projects: cached,
                    errors: [],
                    scannedAt: cached[0]?.lastSeenAt ?? new Date().toISOString(),
                    durationMs: 0
                  }
                }
          )
        },
        (error: unknown) => patch(host, (current) => ({ ...current, scanError: readable(error) }))
      )
      rescan(host)
      // What a listing cut off by the last drop said is not this connection's answer.
      relistNow(host)
      void bridge.invoke('session:activity').then(
        (states) => patch(host, (current) => ({ ...current, activity: new Map(states.map((state) => [state.id, state])) })),
        () => undefined
      )
    }
    read.current = now
  }, [connectedKey, patch, rescan, relistNow])

  const togglePin = useCallback(
    (host: string, path: string) => {
      const held = byHost.get(host)?.pinnedProjects ?? []
      const pinnedProjects = withProjectPinned([...held], path, !isProjectPinned(held, path))
      patch(host, (current) => ({ ...current, pinnedProjects }))
      void bridgesRef.current(host)
        .invoke('settings:write', { pinnedProjects })
        .then(
          (settings) => patch(host, (current) => ({ ...current, pinnedProjects: settings.pinnedProjects })),
          () => patch(host, (current) => ({ ...current, pinnedProjects: held }))
        )
    },
    [byHost, patch]
  )

  const writeSettings = useCallback(
    (host: string, change: SettingsPatch): Promise<string | null> =>
      bridgesRef.current(host)
        .invoke('settings:write', change)
        .then(
          (settings) => {
            patch(host, (current) => ({ ...current, pinnedProjects: settings.pinnedProjects, settings }))
            return null
          },
          (error: unknown) => readable(error)
        ),
    [patch]
  )

  const adopt = useCallback(
    (host: string, record: SessionRecord) =>
      patch(host, (current) =>
        current.sessions.some((session) => session.id === record.id)
          ? { ...current, sessions: current.sessions.map((session) => (session.id === record.id ? record : session)) }
          : { ...current, sessions: [...current.sessions, record] }
      ),
    [patch]
  )

  const forget = useCallback(
    (host: string, id: number) =>
      patch(host, (current) => ({ ...current, sessions: current.sessions.filter((session) => session.id !== id) })),
    [patch]
  )

  return { byHost, rescan, relist: relistNow, togglePin, writeSettings, adopt, forget }
}
