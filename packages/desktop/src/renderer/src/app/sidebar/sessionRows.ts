import {
  isCommandChild,
  liveSessionId,
  OPEN_BEFORE,
  OPEN_BEFORE_OWNER,
  paneId,
  sessionLabel,
  sessionRef,
  agentState,
  type FamilyRow,
  type LiveSession,
  type SessionPrompt,
  type SessionRecord
} from '@floti/core/types'
import type { CapsuleRequest, PanelSubject, SidebarAsk, SidebarGroup, SidebarNotice, SidebarSession } from '@floti/ui'
import type { SessionNow } from '../panels/sessionSubject'
import { isPlainTab, sessionNote, startedAsAgent, startedMs, statusHint, waitedFor } from '../sessionView'
import { commandWord } from '../commandWord'
import type { TerminalRow } from '../plainTerminals'

/** What one computer has for the sidebar. */
export interface HostSessions {
  host: string
  /** Its name, or null while it is the only one. */
  computer: string | null
  /** It cannot be reached now. */
  away: boolean
  /** Its sessions, each with those it started. */
  families: ReadonlyArray<FamilyRow<SessionRecord>>
  /** Its plain terminals. */
  terminals: readonly TerminalRow[]
  /** What runs there outside Floti. */
  outside: readonly LiveSession[]
}

/** What the window knows of them. */
export interface SidebarFacts {
  now: number
  nowOf: (host: string, record: SessionRecord) => SessionNow
  /** What it needs the user for, or its error, in words. */
  statusOf: (host: string, record: SessionRecord) => string | null
  projectOf: (host: string, path: string) => string
  subjectOf: (host: string, record: SessionRecord) => PanelSubject | null
  shownOf: (id: string) => SidebarSession['shown']
  requestOf: (host: string, session: number, prompt: SessionPrompt) => CapsuleRequest | null
  noticeOf: (host: string, session: number) => SidebarNotice | undefined
  /** The public artifacts a session made, by their titles. */
  publicOf: (host: string, session: SessionRecord) => readonly string[]
}

/** What a session and those it started ask, the session itself first. */
function asksOf(host: string, family: FamilyRow<SessionRecord>, facts: SidebarFacts): SidebarAsk[] {
  const asks: SidebarAsk[] = []
  const add = ({ session, children }: FamilyRow<SessionRecord>, child: string | null): void => {
    const { state, prompt } = facts.nowOf(host, session)
    if (state === 'waiting') {
      asks.push({
        id: paneId(sessionRef(session.id, host)),
        child,
        request: prompt === undefined ? null : facts.requestOf(host, session.id, prompt)
      })
    }
    for (const each of children) add(each, sessionLabel(each.session))
  }
  add(family, null)
  return asks
}

/** The public artifacts of a session and those it started, which have no row of their own. */
const publicIn = (host: string, { session, children }: FamilyRow<SessionRecord>, facts: SidebarFacts): string[] => [
  ...facts.publicOf(host, session),
  ...children.flatMap((child) => publicIn(host, child, facts))
]

function sessionRow({ host, computer, away }: HostSessions, family: FamilyRow<SessionRecord>, facts: SidebarFacts): SidebarSession {
  const { session, parentName } = family
  const { state, since, progress } = facts.nowOf(host, session)
  const id = paneId(sessionRef(session.id, host))
  const isCommand = isCommandChild(session)
  const isPlain = isPlainTab(session)
  const waited = waitedFor(state, since, facts.now)
  const note = isCommand
    ? commandWord(session, state, progress)
    : isPlain && state === 'running'
      ? ''
      : sessionNote(state, since, facts.now, { stopped: session.stopped })
  const role = startedAsAgent(session)
  const notice = facts.noticeOf(host, session.id)
  const status = facts.statusOf(host, session)
  const open = publicIn(host, family, facts)
  return {
    host,
    id,
    name: sessionLabel(session),
    project: facts.projectOf(host, session.projectPath ?? session.cwd),
    computer,
    kind: isCommand ? 'command' : isPlain ? 'terminal' : 'agent',
    backend: isCommand || isPlain ? null : (session.backend ?? null),
    state,
    note: waited === undefined ? note : `${note} ${waited}`,
    hint: [session.cwd, status, open.length === 0 ? null : `Public: ${open.join(', ')}`].filter((line) => line !== null).join('\n'),
    ...(open.length > 0 && { isPublic: true }),
    ...(role === undefined ? {} : { role }),
    ...(parentName === null ? {} : { parent: parentName }),
    outside: false,
    ended: session.status !== 'running',
    away,
    shown: facts.shownOf(id),
    asks: away ? [] : asksOf(host, family, facts),
    ...(notice === undefined ? {} : { notice }),
    drag: facts.subjectOf(host, session)
  }
}

const terminalRow = ({ host, computer, away }: HostSessions, { folder, ...row }: TerminalRow, facts: SidebarFacts): SidebarSession => ({
  ...row,
  host,
  project: facts.projectOf(host, folder),
  computer,
  kind: 'terminal',
  backend: null,
  outside: false,
  ended: false,
  away,
  asks: [],
  drag: null
})

function outsideRow({ host, computer, away }: HostSessions, live: LiveSession, facts: SidebarFacts): SidebarSession {
  const status = statusHint(live)
  const isBackground = live.background !== null
  const where = live.cwd === null ? '' : `, in ${live.cwd}`
  return {
    host,
    id: `live:${liveSessionId(live)}`,
    name: live.name ?? (live.cwd === null ? 'Session' : facts.projectOf(host, live.cwd)),
    project: live.name === null || live.cwd === null ? '' : facts.projectOf(host, live.cwd),
    computer,
    kind: 'agent',
    backend: live.backend,
    state: live.activity === null ? null : agentState(live.activity),
    note: isBackground ? 'background' : 'outside Floti',
    hint: `${isBackground ? 'Runs in the background' : 'Started outside Floti'}${where}${status === null ? '' : `\n${status}`}`,
    outside: true,
    ended: false,
    away,
    shown: null,
    asks: [],
    drag: null
  }
}

/** Whether a row stands on top. What runs outside Floti is answered where it runs. */
export const needsUser = ({ state, asks, outside, away }: SidebarSession): boolean =>
  !outside && !away && (state === 'waiting' || asks.length > 0)

/** The groups of one computer, each with the sessions in it by the ids of their rows. */
export interface HostGroups {
  host: string
  computer: string | null
  away: boolean
  groups: ReadonlyArray<{ id: string; name: string; sessions: readonly string[] }>
  /** How many panels are open there with no session. */
  loose: number
}

/** The sidebar's groups, in the person's order, what is open with no session after them (`OPEN_BEFORE`): those with a session that needs the user first. */
export function sidebarGroups(hosts: readonly HostGroups[], rows: readonly SidebarSession[], shown: { host: string; group: string } | null): SidebarGroup[] {
  const asking = new Set(rows.filter(needsUser).map(({ id }) => id))
  const all = hosts.flatMap(({ host, computer, away, groups, loose }) => [
    ...groups.map(
      ({ id, name, sessions }): SidebarGroup => ({
        host,
        id,
        name,
        computer,
        sessions: sessions.length,
        needsYou: sessions.some((each) => asking.has(each)),
        shown: shown?.host === host && shown.group === id,
        away
      })
    ),
    ...(loose === 0
      ? []
      : [
          {
            host,
            id: OPEN_BEFORE_OWNER,
            name: OPEN_BEFORE,
            computer,
            sessions: 0,
            panels: loose,
            needsYou: false,
            shown: shown?.host === host && shown.group === OPEN_BEFORE_OWNER,
            away
          }
        ])
  ])
  return [...all.filter(({ needsYou }) => needsYou), ...all.filter(({ needsYou }) => !needsYou)]
}

/**
 * The sidebar's sessions, of every computer: those that need the user, then
 * the others with the newest first, then what runs outside Floti. Nothing else
 * moves a row, so it is found where it was.
 */
export function sidebarSessions(hosts: readonly HostSessions[], facts: SidebarFacts): SidebarSession[] {
  const own = hosts.flatMap((host) => host.families.map((family) => ({ row: sessionRow(host, family, facts), at: startedMs(family.session) ?? 0 })))
  const rows = [
    ...own.sort((a, b) => b.at - a.at).map(({ row }) => row),
    ...hosts.flatMap((host) => host.terminals.map((terminal) => terminalRow(host, terminal, facts))),
    ...hosts.flatMap((host) => host.outside.map((live) => outsideRow(host, live, facts)))
  ]
  // A terminal goes by its folder, as a session may: there its row says what it is in place of the folder.
  const names = new Set(rows.filter(({ kind }) => kind === 'agent').map(({ name }) => name))
  const told = rows.map((row) => (row.kind === 'terminal' && names.has(row.name) ? { ...row, project: 'Terminal' } : row))
  return [...told.filter(needsUser), ...told.filter((row) => !needsUser(row))]
}

/**
 * All that stands over the last request of the sidebar, each thing that takes
 * a line in its place. As it changes the requests under it move.
 */
export function overRequests(groups: readonly SidebarGroup[], rows: readonly SidebarSession[]): string {
  const last = rows.findLastIndex(({ asks }) => asks.some(({ request }) => request !== null))
  if (last < 0) return ''
  const lines = rows
    .slice(0, last + 1)
    .map(({ host, id, asks, notice }) => [host, id, notice?.key ?? null, asks.map((ask) => [ask.id, ask.request !== null, ask.request?.problem ?? null])])
  return JSON.stringify([groups.length, lines])
}
