import {
  isCommandChild,
  liveSessionId,
  OPEN_BEFORE,
  OPEN_BEFORE_OWNER,
  paneId,
  panelsOf,
  placeRects,
  sessionLabel,
  sessionRef,
  agentState,
  type Arrangement,
  type FamilyRow,
  type LiveSession,
  type PanelRef,
  type PaneRect,
  type SessionPrompt,
  type SessionRecord
} from '@floti/core/types'
import type { BesidePanel, CapsuleRequest, PanelSubject, SidebarAsk, SidebarGroup, SidebarNotice, SidebarSession } from '@floti/ui'
import type { GroupInside } from '../groups/useGroups'
import { plainTitle } from '../arranging/describe'
import { panelSubject, type PanelFacts } from '../panels/panelSubject'
import type { SessionNow } from '../panels/sessionSubject'
import { isPlainSession, sessionNote, startedAsAgent, startedMs, statusHint, waitedFor } from '../sessionView'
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
  /** Its plain terminals of no session. */
  terminals: readonly TerminalRow[]
  /** What else is open there with no session: files, web pages, artifacts. */
  loose: readonly LoosePanel[]
  /** What runs there outside Floti. */
  outside: readonly LiveSession[]
}

/** A panel that stands beside no session, by its id. */
export interface LoosePanel {
  id: string
  subject: PanelSubject
  /** The project it is of, by its name, or empty. */
  project: string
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
  /** What is open beside a session, in its own arrangement. */
  besideOf: (host: string, session: SessionRecord) => readonly BesidePanel[]
  /** The terminals of a session whose program needs the user. */
  terminalsAsking: (host: string, session: number) => readonly SidebarAsk[]
  requestOf: (host: string, session: number, prompt: SessionPrompt) => CapsuleRequest | null
  noticeOf: (host: string, session: number) => SidebarNotice | undefined
  /** The public artifacts a session made, by their titles. */
  publicOf: (host: string, session: SessionRecord) => readonly string[]
}

/**
 * These panels as the card of a session's row lists them, by the names their
 * headers have. A web page with no title goes by its address, without what may
 * be secret in it. What the window does not know is left out.
 */
export const besidePanels = (panels: readonly PanelRef[], facts: PanelFacts): BesidePanel[] =>
  panels.flatMap((ref) => {
    const subject = panelSubject(ref, null, facts)
    if (subject === undefined) return []
    const address = ref.kind === 'browser' && ref.page !== undefined ? facts.pageOf(ref.page)?.url : undefined
    return [{ id: paneId(ref), name: ref.kind === 'browser' ? plainTitle(subject.name, address) : subject.name, icon: subject.icon }]
  })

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
    asks.push(...facts.terminalsAsking(host, session.id))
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

/** A project's name for a row, but where the row goes by it already, numbered or not: "app 2". */
const besideName = (name: string, project: string): string => (name.replace(/ \d+$/, '') === project || name === project ? '' : project)

function sessionRow({ host, computer, away }: HostSessions, family: FamilyRow<SessionRecord>, facts: SidebarFacts): SidebarSession {
  const { session, parentName } = family
  const { state, since, progress } = facts.nowOf(host, session)
  const id = paneId(sessionRef(session.id, host))
  const isCommand = isCommandChild(session)
  const isPlain = isPlainSession(session)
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
  const name = sessionLabel(session)
  return {
    host,
    id,
    name,
    project: besideName(name, facts.projectOf(host, session.projectPath ?? session.cwd)),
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
    beside: facts.besideOf(host, session),
    ...(notice === undefined ? {} : { notice }),
    drag: facts.subjectOf(host, session)
  }
}

function terminalRow({ host, computer, away }: HostSessions, { folder, number, ...row }: TerminalRow, facts: SidebarFacts): SidebarSession {
  const project = facts.projectOf(host, folder)
  const name = number === undefined ? row.name : `${row.name} ${String(number)}`
  return {
    ...row,
    host,
    name,
    project: besideName(row.name, project),
    computer,
    kind: 'terminal',
    backend: null,
    outside: false,
    ended: false,
    away,
    asks: [],
    drag: away ? null : { name, icon: { kind: 'terminal' }, owner: null, facts: ['Terminal', project] }
  }
}

const looseRow = ({ host, computer, away }: HostSessions, { id, subject, project }: LoosePanel, facts: SidebarFacts): SidebarSession => ({
  host,
  id,
  name: subject.name,
  project: besideName(subject.name, project),
  computer,
  kind: 'panel',
  icon: subject.icon,
  backend: null,
  state: null,
  note: '',
  hint: [subject.name, ...subject.facts].join(' · '),
  outside: false,
  ended: false,
  away,
  shown: facts.shownOf(id),
  isPublic: subject.isPublic,
  asks: [],
  drag: away ? null : subject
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
  groups: ReadonlyArray<{ id: string; name: string } & GroupInside>
  /** The tabs an earlier build left there with no session, until they are opened (`OPEN_BEFORE`). */
  openBefore: Arrangement | undefined
}

/** Where the panels of an arrangement stand, as its group's icon draws them. */
const layoutOf = ({ tiled }: Arrangement): PaneRect[] => [...placeRects(tiled.root).values()]

/**
 * The sidebar's groups, in the person's order, what was open before there were
 * panels after them: those with a session that needs the user first, and in
 * each group too. A session in several has a row in each, and what it asks
 * under the first of them.
 */
export function sidebarGroups(hosts: readonly HostGroups[], rows: readonly SidebarSession[], shown: { host: string; group: string } | null): SidebarGroup[] {
  const byId = new Map(rows.map((row) => [`${row.host} ${row.id}`, row]))
  const under = (host: string, isShown: boolean, sessions: readonly string[]): SidebarSession[] => {
    const all = sessions.flatMap((id): SidebarSession[] => {
      const row = byId.get(`${host} ${id}`)
      return row === undefined ? [] : [{ ...row, project: '', beside: undefined, shown: isShown && row.shown === 'focused' ? 'focused' : null }]
    })
    return [...all.filter(needsUser), ...all.filter((row) => !needsUser(row))]
  }
  const all = hosts.flatMap(({ host, computer, away, groups, openBefore }) => [
    ...groups.map(({ id, name, sessions, panels, ended, arrangement }): SidebarGroup => {
      const isShown = shown?.host === host && shown.group === id
      const inIt = under(host, isShown, sessions)
      return {
        host,
        id,
        name,
        computer,
        sessions: sessions.length,
        panels,
        ended,
        layout: layoutOf(arrangement),
        rows: inIt,
        needsYou: inIt.some(needsUser),
        shown: isShown,
        away
      }
    }),
    ...(openBefore === undefined
      ? []
      : [
          {
            host,
            id: OPEN_BEFORE_OWNER,
            name: OPEN_BEFORE,
            computer,
            sessions: 0,
            panels: panelsOf(openBefore).length,
            ended: [],
            layout: layoutOf(openBefore),
            rows: [],
            loose: true,
            needsYou: false,
            shown: false,
            away
          }
        ])
  ])
  const asked = new Set<string>()
  return [...all.filter(({ needsYou }) => needsYou), ...all.filter(({ needsYou }) => !needsYou)].map((group) => ({
    ...group,
    rows: group.rows.map((row) => {
      const key = `${row.host} ${row.id}`
      if (!asked.has(key)) {
        asked.add(key)
        return row
      }
      return { ...row, asks: [], notice: undefined }
    })
  }))
}

/** The rows that stand under no group. */
export function inNoGroup(rows: readonly SidebarSession[], groups: readonly SidebarGroup[]): SidebarSession[] {
  const grouped = new Set(groups.flatMap((group) => group.rows.map(({ host, id }) => `${host} ${id}`)))
  return rows.filter(({ host, id }) => !grouped.has(`${host} ${id}`))
}

/**
 * The sidebar's sessions, of every computer: those that need the user, then
 * the others with the newest first, then what is open with no session, then
 * what runs outside Floti. Nothing else moves a row, so it is found where it was.
 */
export function sidebarSessions(hosts: readonly HostSessions[], facts: SidebarFacts): SidebarSession[] {
  const own = hosts.flatMap((host) => host.families.map((family) => ({ row: sessionRow(host, family, facts), at: startedMs(family.session) ?? 0 })))
  const rows = [
    ...own.sort((a, b) => b.at - a.at).map(({ row }) => row),
    ...hosts.flatMap((host) => host.terminals.map((terminal) => terminalRow(host, terminal, facts))),
    ...hosts.flatMap((host) => host.loose.map((panel) => looseRow(host, panel, facts))),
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
export function overRequests(groups: readonly SidebarGroup[], sessions: readonly SidebarSession[]): string {
  const rows = [...groups.flatMap((group) => group.rows.map((row) => ({ ...row, id: `${group.id} ${row.id}` }))), ...sessions]
  const last = rows.findLastIndex(({ asks }) => asks.some(({ request }) => request !== null))
  if (last < 0) return ''
  const lines = rows
    .slice(0, last + 1)
    .map(({ host, id, asks, notice }) => [host, id, notice?.key ?? null, asks.map((ask) => [ask.id, ask.request !== null, ask.request?.problem ?? null])])
  return JSON.stringify([groups.map(({ host, id }) => [host, id]), lines])
}
