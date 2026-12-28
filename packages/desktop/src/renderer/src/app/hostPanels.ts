import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  LOCAL_HOST_KEY,
  childMark,
  hostOf,
  isSessionOn,
  paneId,
  sessionLabel,
  type ChildMember,
  type CloseParentPlan,
  type PaneRef,
  type SessionRecord,
  type SessionRef,
  type UrgentState
} from '@floti/core/types'
import type { ConfirmChild } from '@floti/ui'
import type { DesktopBridge, SessionConfirmRequest } from '../../../shared/ipc'
import { releaseTerminal } from './terminals'
import type { HostWorkspace } from './useHostWorkspaces'

/**
 * The window's sessions across hosts: which of a host's panels stay while that
 * host is away, which sessions each host's connection carries, and the
 * question a host asks before a running session ends. App wires these; each
 * is tested here without the window.
 */

/** What the window knows of the hosts on other computers, for deciding whether one of their panels stays. */
export interface RemotePanelsView {
  /** Whether this device's settings have been read: until then, no host is known to be gone. */
  settingsLoaded: boolean
  /** The hosts on other computers this device has added. */
  listed: readonly string[]
  /** What the window has read of each, by id (`useHostWorkspaces`). */
  byHost: ReadonlyMap<string, Pick<HostWorkspace, 'discovery' | 'sessions' | 'listed'>>
  /** Whether `host` still keeps an artifact: null while it does not say. */
  artifact: (host: string, artifact: string) => boolean | null
  /**
   * Whether `host`'s plugin still declares `tab`: null while that host's list
   * has not been read, which is no word that it has gone.
   */
  pluginTab: (host: string, plugin: string, tab: string) => boolean | null
}

/**
 * Whether a panel of a host on another computer stays, or undefined for any panel
 * that is not one (this PC's are App's own to decide).
 *
 * A panel stays while its host is away: a session there is still running, and
 * its panel keeps its last screen and reattaches once the host is back. It goes
 * once its host is removed from this device, or once that host's own word
 * (its scan, its session list, its plugin list) says its thing is gone. An
 * agent's page, or a new agent's, stays while its host is listed: the page
 * itself closes once that host no longer has the agent.
 */
export function keepRemotePanel(ref: PaneRef, view: RemotePanelsView): boolean | undefined {
  const host = hostOf(ref)
  if (host === LOCAL_HOST_KEY) return undefined
  if (
    ref.kind !== 'project' &&
    ref.kind !== 'session' &&
    ref.kind !== 'plugin' &&
    ref.kind !== 'agent' &&
    ref.kind !== 'agent-draft' &&
    ref.kind !== 'artifact' &&
    ref.kind !== 'files'
  )
    return undefined
  if (!view.settingsLoaded) return true
  if (!view.listed.includes(host)) return false
  const work = view.byHost.get(host)
  switch (ref.kind) {
    case 'project': {
      const scanned = work?.discovery ?? null
      return scanned === null || scanned.projects.some((project) => project.path === ref.path)
    }
    case 'session':
      return work === undefined || !work.listed || work.sessions.some((session) => session.id === ref.id)
    case 'plugin':
      return view.pluginTab(host, ref.plugin, ref.tab) ?? true
    case 'artifact':
      return view.artifact(host, ref.artifact) ?? true
    // It says itself what it cannot read.
    case 'files':
    case 'agent':
    case 'agent-draft':
      return true
  }
}

/** The ids of `host`'s sessions among these panels. */
const sessionIds = (panels: readonly PaneRef[], host: string): number[] =>
  [...new Set(panels.flatMap((ref) => (isSessionOn(ref, host) ? [ref.id] : [])))].sort((a, b) => a - b)

/** Tells one host's connection which of its sessions are shown in this window. */
export type ShowSessionTabs = (ids: readonly number[], host: string) => void

/**
 * Which sessions each host's connection carries: those among `live`, the
 * panels whose terminals this window keeps. One that leaves them has its
 * stream let go and its terminal ended here; the session runs on, and the
 * stream it is shown on next starts with its screen as it is then. A session
 * that ended has no such stream, so the terminal of each of `ended`, the
 * panels held of those, is kept while its panel is.
 *
 * This PC's host is told each time they change. Each host on another
 * computer is told while the window is connected to it, and told again each
 * time it is connected again: a panel whose host dropped kept its last
 * screen, and reattaches here.
 */
export function useCarriedSessions(
  live: readonly PaneRef[],
  ended: readonly PaneRef[],
  connected: readonly string[],
  show: ShowSessionTabs
): void {
  const showRef = useRef(show)
  useEffect(() => {
    showRef.current = show
  }, [show])
  const hosts = useMemo(() => [LOCAL_HOST_KEY, ...connected], [connected])
  /** Compared as one string: `live` is made anew with every change to a panel. */
  const carried = JSON.stringify(hosts.map((host) => [host, sessionIds(live, host)]))
  const told = useRef(new Map<string, string>())
  useEffect(() => {
    const now = JSON.parse(carried) as [string, number[]][]
    for (const host of [...told.current.keys()]) {
      if (!now.some(([each]) => each === host)) told.current.delete(host)
    }
    for (const [host, ids] of now) {
      const [before, after] = [told.current.get(host) ?? '', ids.join(',')]
      told.current.set(host, after)
      // A host is told when it has something shown, and once more when the last of it goes.
      if (before !== after) showRef.current(ids, host)
    }
  }, [carried])

  const kept = useRef(new Map<string, SessionRef>())
  useEffect(() => {
    const now = new Map([...live, ...ended].flatMap((ref) => (ref.kind === 'session' ? [[paneId(ref), ref] as const] : [])))
    for (const [id, ref] of kept.current) if (!now.has(id)) releaseTerminal(ref.id, hostOf(ref))
    kept.current = now
  }, [live, ended])
}

/** Every host's bridge, as the window reaches them (`eachHostBridge` and `bridgeFor` in `bridge.ts`). */
export interface HostBridgeReach {
  each: (listener: (host: string, bridge: DesktopBridge) => void) => () => void
  bridgeFor: (host: string) => DesktopBridge
}

export interface SessionConfirm {
  /** The question in front, and the host that asked it; null when none is. */
  ask: { host: string; request: SessionConfirmRequest } | null
  /** Answers it on the bridge of the host that asked. `keep` is the quit question's Keep running. */
  answer: (agreed: boolean, keep?: boolean) => void
}

/**
 * "This session is still running", asked by a host and answered here. Each
 * host asks on its own bridge and is answered on it, and one on another
 * computer names itself in what it asks. The answer is sent only while a
 * question is in front: a second reply is for a decision already taken.
 */
export function useSessionConfirm(reach: HostBridgeReach): SessionConfirm {
  const [ask, setAsk] = useState<SessionConfirm['ask']>(null)
  const reachRef = useRef(reach)
  useEffect(() => {
    reachRef.current = reach
  }, [reach])
  useEffect(() => {
    const offs: (() => void)[] = []
    const stop = reachRef.current.each((host, bridge) => {
      offs.push(bridge.on('session:confirm', (request) => setAsk({ host, request })))
    })
    return () => {
      stop()
      for (const off of offs) off()
    }
  }, [])
  const answer = useCallback(
    (agreed: boolean, keep = false) => {
      if (ask === null) return
      const { host, request } = ask
      reachRef.current
        .bridgeFor(host)
        .send('session:confirmed', keep ? { id: request.id, agreed, keep } : { id: request.id, agreed })
      setAsk(null)
    },
    [ask]
  )
  return { ask, answer }
}

/**
 * The children a close question names: those that end with the session being
 * ended (`endingIds`), and those started to outlive it (`outlivingIds`),
 * each with the dot or glyph it wears. The ids are the host's, from its own
 * question for a close another client made and from the window's for its own,
 * so the dialog draws the same list for both. A child this window does not list
 * is left out: it has no name to show.
 */
export function confirmChildren<T extends ChildMember>(
  request: Pick<SessionConfirmRequest, 'endingIds' | 'outlivingIds'>,
  sessions: readonly T[],
  stateOf: (session: T) => UrgentState | null
): CloseParentPlan<T> {
  const named = (ids: readonly number[] | undefined): CloseParentPlan<T>['ends'] =>
    (ids ?? []).flatMap((id) => {
      const child = sessions.find((session) => session.id === id)
      return child === undefined ? [] : [{ child, mark: childMark(child, stateOf(child)) }]
    })
  return { ends: named(request.endingIds), outlives: named(request.outlivingIds) }
}

/**
 * A child as the close question lists it: its dot or glyph, its name and, at
 * the right, its agent and branch, or `command · <its command line>` for one
 * that runs a command.
 */
export function confirmRows(
  plan: CloseParentPlan<SessionRecord & ChildMember>
): { ends: ConfirmChild[]; outlives: ConfirmChild[] } {
  const row = ({ child, mark }: CloseParentPlan<SessionRecord & ChildMember>['ends'][number]): ConfirmChild => ({
    id: child.id,
    name: sessionLabel(child),
    mark,
    facts: (mark.glyph === 'command' ? ['command', child.command] : [child.agent, child.branch]).filter((part): part is string => part !== null && part !== undefined && part !== '')
  })
  return { ends: plan.ends.map(row), outlives: plan.outlives.map(row) }
}

/**
 * A host's own close question names the session and not the host it asks for:
 * it does not know the name this window gives it. The window adds it, as the
 * questions it asks itself have it ("on this PC’s host"), and leaves a question
 * that already names a host, and every other question, as it is.
 */
export function hostQuestionMessage(message: string, host: string): string {
  const suffix = ' is still running.'
  return message.endsWith(suffix) ? `${message.slice(0, -1)} on ${host}.` : message
}
