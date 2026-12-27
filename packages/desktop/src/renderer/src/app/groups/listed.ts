import { hostOf, LOCAL_HOST_KEY, sessionRef, type PanelRef, type RestorableSession, type SessionRecord, type SessionRef } from '@floti/core/types'
import type { KeptPanel, PanelShows, PlainTerminal } from '../../../../shared/host/protocol'

/** What the window knows of a host, to say its panels in the window's words and back. */
export interface HostFacts {
  host: string
  sessions: readonly SessionRecord[]
  terminals: readonly PlainTerminal[]
  /** What a crash took and a restore may bring back. Until that is answered each stands as the row it was. */
  awaited: ReadonlyArray<Pick<RestorableSession, 'id' | 'conversationId'>>
  /** The project a file is in, or its folder. */
  rootOf: (path: string) => string
  /** The window's own number for a terminal it has not drawn. */
  terminalId: (terminal: PlainTerminal) => number
}

/** A panel the host lists that this window can show. */
export interface PanelHere {
  /** The host's id of it. */
  panel: number
  ref: PanelRef
  maker: SessionRef | null
  kept: boolean
}

/** The project a file is in, the innermost where one is in another, or else its folder. */
export function rootOfFile(path: string, projects: readonly string[]): string {
  const holds = (folder: string): boolean => path.startsWith(folder) && /[\\/]/.test(path.charAt(folder.length))
  const found = projects.filter(holds).sort((a, b) => b.length - a.length)[0]
  return found ?? path.replace(/[\\/][^\\/]*$/, '')
}

const newestFirst = (a: SessionRecord, b: SessionRecord): number => b.id - a.id

/** The session with this lasting id, as its newest row has it, or null where the host lists none. */
export function sessionOfThread({ host, sessions }: Pick<HostFacts, 'host' | 'sessions'>, thread: string): SessionRef | null {
  const row = sessions.filter((each) => each.thread === thread).sort(newestFirst)[0]
  return row === undefined ? null : sessionRef(row.id, host)
}

function sessionOfPanel(thread: string, session: KeptPanel['session'], facts: HostFacts): SessionRef | null {
  const lost =
    session == null
      ? undefined
      : facts.awaited.find(({ id, conversationId }) => id === session.id || (conversationId !== undefined && conversationId === session.conversationId))
  return lost === undefined ? sessionOfThread(facts, thread) : sessionRef(lost.id, facts.host)
}

function refOf({ shows, session }: KeptPanel, facts: HostFacts): PanelRef | null {
  const on = facts.host === LOCAL_HOST_KEY ? {} : { host: facts.host }
  switch (shows.kind) {
    case 'session':
      return sessionOfPanel(shows.session, session, facts)
    case 'file':
      return { kind: 'file', root: facts.rootOf(shows.path), path: shows.path, ...on }
    case 'terminal': {
      const terminal = facts.terminals.find(({ id, startedAtMs }) => id === shows.id && startedAtMs === shows.startedAtMs)
      return terminal === undefined
        ? null
        : { kind: 'terminal', id: facts.terminalId(terminal), path: terminal.folder, pterm: shows.id, startedAtMs: shows.startedAtMs, ...on }
    }
    // Each device has web pages of its own.
    default:
      return null
  }
}

/** The panels a host lists that can be shown here. One of a session or terminal it no longer lists is left out, and is not taken for closed. */
export const panelsHere = (panels: readonly KeptPanel[], facts: HostFacts): PanelHere[] => {
  const makerOf = (thread: string): SessionRef | null =>
    sessionOfPanel(thread, panels.find(({ shows }) => shows.kind === 'session' && shows.session === thread)?.session ?? null, facts)
  return panels.flatMap((panel): PanelHere[] => {
    const ref = refOf(panel, facts)
    return ref === null ? [] : [{ panel: panel.id, ref, maker: panel.maker === null ? null : makerOf(panel.maker), kept: panel.kept }]
  })
}

/** A session of a group that ended and that the window lists no more, with what resumes it. */
export interface EndedInGroup {
  /** The host's id of its panel. */
  panel: number
  /** The session's row, which the host brings it back from. */
  id: number
  name: string
  conversation: string
  backend: string
}

/** The sessions among a group's panels that ended and can be resumed. One a crash took is the restore offer's. */
export const endedHere = (panels: readonly KeptPanel[], facts: HostFacts): EndedInGroup[] =>
  panels.flatMap(({ id: panel, shows, session }): EndedInGroup[] =>
    shows.kind !== 'session' || session?.conversationId == null || sessionOfPanel(shows.session, session, facts) !== null
      ? []
      : [{ panel, id: session.id, name: session.name, conversation: session.conversationId, backend: session.backend }]
  )

export const threadOf = ({ sessions }: Pick<HostFacts, 'sessions'>, { id }: SessionRef): string | undefined =>
  sessions.find((each) => each.id === id)?.thread

/** What the host is told a panel shows, or null for one that is this device's own, or belongs to a session by itself: its children, commands and artifacts. */
export function showsOf(ref: PanelRef, facts: Pick<HostFacts, 'host' | 'sessions'>): PanelShows | null {
  if (hostOf(ref) !== facts.host) return null
  if (ref.kind === 'file') return { kind: 'file', path: ref.path }
  if (ref.kind === 'terminal') {
    return ref.pterm === undefined || ref.startedAtMs === undefined ? null : { kind: 'terminal', id: ref.pterm, startedAtMs: ref.startedAtMs }
  }
  if (ref.kind !== 'session') return null
  const record = facts.sessions.find(({ id }) => id === ref.id)
  return record?.thread === undefined || record.parentId != null ? null : { kind: 'session', session: record.thread }
}
