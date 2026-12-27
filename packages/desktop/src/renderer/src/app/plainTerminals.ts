import type { PaneRef, ReportedState, SessionRef, TerminalRef } from '@floti/core/types'
import { isReportedState, LOCAL_HOST_KEY, paneId, reportedWord, runsIn } from '@floti/core/types'
import type { MenuEntry, SidebarAsk, SidebarSession } from '@floti/ui'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import { statusHint } from './sessionView'

/**
 * What the window makes of the plain terminals open on each host: what a panel
 * calls one, the rows the sessions tree lists them in, which saved panels still
 * have theirs.
 */

/**
 * What a terminal is called: what runs in it, by the title that program gave
 * or else its own name, and `folder` while the shell is at its prompt.
 */
export const terminalName = (terminal: PlainTerminal | undefined, folder: string): string =>
  (terminal && runsIn(terminal)) ?? folder

/** The state the program in a terminal reports, or null where none does. */
export function terminalState(terminal: PlainTerminal | undefined): ReportedState | null {
  const activity = terminal?.report?.activity
  return isReportedState(activity) ? activity : null
}

/** That state in words, or null. */
function terminalWord(terminal: PlainTerminal | undefined): string | null {
  const state = terminalState(terminal)
  return state === null ? null : reportedWord(state, terminal?.report?.progress)
}

/** `place`, a terminal's hover text, with what its program waits on or its error's message on a line under it. */
export function terminalHint(place: string, terminal: PlainTerminal | undefined): string {
  const status = statusHint(terminal?.report)
  return status === null ? place : `${place}\n${status}`
}

/**
 * Whether `ref` names `terminal`: its number and its start both, as a host that
 * starts anew uses its numbers again. A start the host does not list is one
 * the panel does not have either.
 */
const names = (ref: TerminalRef, terminal: PlainTerminal): boolean =>
  ref.pterm === terminal.id && (ref.startedAtMs ?? null) === terminal.startedAtMs

/** Whether a panel shows `terminal`: it names it, or has it drawn here while its start is not known to both. */
const shows = (ref: TerminalRef, terminal: PlainTerminal, there: HostTerminals): boolean =>
  names(ref, terminal) ||
  (ref.pterm === terminal.id &&
    (ref.startedAtMs === undefined || terminal.startedAtMs === null) &&
    there.here.has(terminal.id))

/** The terminal a panel shows, as its host lists it. */
export function terminalOfTab(
  ref: TerminalRef,
  all: ReadonlyMap<string, HostTerminals>
): PlainTerminal | undefined {
  const there = all.get(ref.host ?? LOCAL_HOST_KEY)
  return there?.open?.find((terminal) => shows(ref, terminal, there))
}

/**
 * A terminal's panel with when its terminal started, as its host lists it, for
 * one whose shell runs here (`runs`): only that is known to be the terminal
 * that has its number now.
 */
export const learnStart = (
  ref: TerminalRef,
  all: ReadonlyMap<string, HostTerminals>,
  runs: (ref: TerminalRef) => boolean
): TerminalRef => {
  const startedAtMs =
    all.get(ref.host ?? LOCAL_HOST_KEY)?.open?.find((terminal) => terminal.id === ref.pterm)?.startedAtMs ?? null
  return startedAtMs === null || startedAtMs === ref.startedAtMs || !runs(ref) ? ref : { ...ref, startedAtMs }
}

/**
 * Whether `terminal` is this device's own, which closing its panel here ends: its
 * host says this device opened it, or, where the host cannot say who did, this
 * window did (`byWindow`). Any other is left running.
 */
export function openedHere(terminal: PlainTerminal | undefined, device: string | null, byWindow: boolean): boolean {
  const by = terminal?.openedBy ?? null
  if (by === null) return byWindow
  return !by.phone && (device === null ? byWindow : by.fingerprint === device)
}

/**
 * Whether a terminal panel that is not drawn yet, as after a restart, still has
 * its terminal: true until its host has said what is open there.
 */
export function hasTerminal(ref: TerminalRef, all: ReadonlyMap<string, HostTerminals>): boolean {
  if (ref.pterm === undefined) return true
  const there = all.get(ref.host ?? LOCAL_HOST_KEY)?.open ?? null
  return there === null || there.some((each) => names(ref, each))
}

/** The terminals among these panels. */
export const terminalPanels = (panels: readonly PaneRef[]): TerminalRef[] =>
  panels.filter((ref): ref is TerminalRef => ref.kind === 'terminal')

/** A terminal with no panel here, as the tree names its row. */
const ROW = 'pterm:'
/** The terminal panel a tree row stands for, or undefined for any other row. */
export const tabOfRow = (id: string, tabs: readonly TerminalRef[]): TerminalRef | undefined =>
  tabs.find((ref) => paneId(ref) === id)
/** The host's id of the terminal a tree row stands for, or null for any other row. */
export const terminalOfRow = (id: string): number | null => (id.startsWith(ROW) ? Number(id.slice(ROW.length)) : null)

/** A terminal as the sidebar lists it. */
export type TerminalRow = Pick<SidebarSession, 'id' | 'name' | 'apart' | 'state' | 'note' | 'hint' | 'shown'> & {
  folder: string
  /** What tells it from the others of its name, which it is said with. */
  number?: number
}

/** A terminal that stands beside a session as its own. */
export interface OwnedTerminal {
  ref: TerminalRef
  maker: SessionRef
}

/** The id of the row a terminal has, or would have. */
function rowOf(terminal: PlainTerminal, tabs: readonly TerminalRef[], there: HostTerminals): string {
  const tab = tabs.find((ref) => shows(ref, terminal, there))
  return tab === undefined ? `${ROW}${String(terminal.id)}` : paneId(tab)
}

/** The terminals of session `maker` whose program needs the user, as its row says them. */
export function terminalAsks(
  terminals: HostTerminals | undefined,
  tabs: readonly TerminalRef[],
  owned: readonly OwnedTerminal[],
  maker: SessionRef,
  folderName: (path: string) => string
): SidebarAsk[] {
  if (terminals === undefined) return []
  const its = owned.filter((each) => paneId(each.maker) === paneId(maker))
  return (terminals.open ?? [])
    .filter((terminal) => terminalState(terminal) === 'waiting' && its.some(({ ref }) => shows(ref, terminal, terminals)))
    .map((terminal) => ({ id: rowOf(terminal, tabs, terminals), child: terminalName(terminal, folderName(terminal.folder)), request: null }))
}

/**
 * One host's terminals of no session as rows of the sidebar: those with a panel here, and those with none, which a
 * press opens here. One drawn on its project's page is not listed twice, and one of a session (`owned`) is found there.
 */
export function terminalRows(
  terminals: HostTerminals | undefined,
  tabs: readonly TerminalRef[],
  view: { folderName: (path: string) => string; shown: (tab: string) => SidebarSession['shown'] },
  owned: readonly OwnedTerminal[] = []
): TerminalRow[] {
  const rows = (terminals?.open ?? []).flatMap((terminal): TerminalRow[] => {
    if (terminals !== undefined && owned.some(({ ref }) => shows(ref, terminal, terminals))) return []
    const tab = tabs.find((ref) => terminals !== undefined && shows(ref, terminal, terminals))
    const drawn = terminals?.here.has(terminal.id) === true
    if (tab === undefined && drawn) return []
    const id = tab === undefined ? `${ROW}${String(terminal.id)}` : paneId(tab)
    const from = openedHere(terminal, terminals?.device ?? null, drawn) ? '' : (terminal.openedBy?.name ?? '')
    return [
      {
        folder: terminal.folder,
        id,
        name: terminalName(terminal, view.folderName(terminal.folder)),
        apart: 'terminal',
        state: terminalState(terminal),
        note: [terminalWord(terminal), from].filter(Boolean).join(' · '),
        hint: terminalHint(`Terminal · ${terminal.folder}`, terminal),
        shown: tab === undefined ? null : view.shown(id)
      }
    ]
  })
  return rows.map((row) => {
    const same = rows.filter(({ name }) => name === row.name)
    return same.length === 1 ? row : { ...row, number: same.indexOf(row) + 1 }
  })
}

/**
 * One host's terminals whose program needs the user, each by the pane or the
 * tree row that shows it: its panel, the page of the project it is drawn on, or
 * the row a press opens a panel from.
 */
export function waitingTerminals(
  terminals: HostTerminals | undefined,
  tabs: readonly TerminalRef[]
): Array<{ id: string; folder: string; onPage: boolean }> {
  return (terminals?.open ?? []).flatMap((terminal): Array<{ id: string; folder: string; onPage: boolean }> => {
    if (terminals === undefined || terminalState(terminal) !== 'waiting') return []
    const { folder } = terminal
    const tab = tabs.find((ref) => shows(ref, terminal, terminals))
    if (tab !== undefined) return [{ id: paneId(tab), folder, onPage: false }]
    return terminals.here.has(terminal.id)
      ? [{ id: paneId({ kind: 'project', path: folder }), folder, onPage: true }]
      : [{ id: `${ROW}${String(terminal.id)}`, folder, onPage: false }]
  })
}

/** A terminal's own menu: closing its panel leaves it running. */
export const TERMINAL_MENU: MenuEntry[] = [{ kind: 'item', id: 'end-terminal', label: 'End terminal' }]
