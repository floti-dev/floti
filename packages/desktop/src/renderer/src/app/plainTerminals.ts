import type { PaneLayout, ReportedState, TerminalRef } from '@floti/core/types'
import { isReportedState, LOCAL_HOST_KEY, mapTerminals, paneId, reportedWord, runsIn } from '@floti/core/types'
import type { CrumbTone, MenuEntry, Tab, TreeSession } from '@floti/ui'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import { KEEP_RUNNING } from './sessionTabMenu'
import { reportedStatus, statusHint } from './sessionView'

/**
 * What the window makes of the plain terminals open on each host: what a tab
 * calls one, the rows the sessions tree lists them in, which saved tabs still
 * have theirs, and what closing one does.
 */

/** The terminal tab menu's End terminal, for one another device opened. */
export const END_TERMINAL = 'end-terminal'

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

/** What a terminal's tab adds while its program reports: the terminal glyph in the state's tone, as a command's has. */
export function terminalTab(terminal: PlainTerminal | undefined): Pick<Tab, 'indicator' | 'command' | 'stateWord'> | null {
  const state = terminalState(terminal)
  const stateWord = terminalWord(terminal)
  return state === null || stateWord === null ? null : { indicator: state, command: true, stateWord }
}

/** What a terminal's crumb says while its program reports. */
export function terminalStatus(
  terminal: PlainTerminal | undefined,
  now: number
): { text: string; tone: CrumbTone } | undefined {
  const state = terminalState(terminal)
  const report = terminal?.report
  if (state === null || report === undefined) return undefined
  return reportedStatus(state, { since: report.sinceMs, now, message: report.message, progress: report.progress })
}

/** `place`, a terminal's hover text, with what its program waits on or its error's message on a line under it. */
export function terminalHint(place: string, terminal: PlainTerminal | undefined): string {
  const status = statusHint(terminal?.report)
  return status === null ? place : `${place}\n${status}`
}

/**
 * Whether `ref` names `terminal`: its number and its start both, as a host that
 * starts anew uses its numbers again. A start the host does not list is one
 * the tab does not have either.
 */
const names = (ref: TerminalRef, terminal: PlainTerminal): boolean =>
  ref.pterm === terminal.id && (ref.startedAtMs ?? null) === terminal.startedAtMs

/** Whether a tab shows `terminal`: it names it, or has it drawn here while its start is not known to both. */
const shows = (ref: TerminalRef, terminal: PlainTerminal, there: HostTerminals): boolean =>
  names(ref, terminal) ||
  (ref.pterm === terminal.id &&
    (ref.startedAtMs === undefined || terminal.startedAtMs === null) &&
    there.here.has(terminal.id))

/** The terminal a tab shows, as its host lists it. */
export function terminalOfTab(
  ref: TerminalRef,
  all: ReadonlyMap<string, HostTerminals>
): PlainTerminal | undefined {
  const there = all.get(ref.host ?? LOCAL_HOST_KEY)
  return there?.open?.find((terminal) => shows(ref, terminal, there))
}

/**
 * The layout with when each tab's terminal started, as its host lists it, for
 * the tabs whose shell runs here (`runs`): only those are known to be the
 * terminal that has their number now.
 */
export const learnStarts = (
  layout: PaneLayout,
  all: ReadonlyMap<string, HostTerminals>,
  runs: (ref: TerminalRef) => boolean
): PaneLayout =>
  mapTerminals(layout, (ref) => {
    const startedAtMs =
      all.get(ref.host ?? LOCAL_HOST_KEY)?.open?.find((terminal) => terminal.id === ref.pterm)?.startedAtMs ?? null
    return startedAtMs === null || startedAtMs === ref.startedAtMs || !runs(ref) ? ref : { ...ref, startedAtMs }
  })

/**
 * Whether `terminal` is this device's own, which closing its tab here ends: its
 * host says this device opened it, or, where the host cannot say who did, this
 * window did (`byWindow`). Any other is left running.
 */
export function openedHere(terminal: PlainTerminal | undefined, device: string | null, byWindow: boolean): boolean {
  const by = terminal?.openedBy ?? null
  if (by === null) return byWindow
  return !by.phone && (device === null ? byWindow : by.fingerprint === device)
}

/**
 * Whether a terminal tab that is not drawn yet, as after a restart, still has
 * its terminal: true until its host has said what is open there.
 */
export function hasTerminal(ref: TerminalRef, all: ReadonlyMap<string, HostTerminals>): boolean {
  if (ref.pterm === undefined) return true
  const there = all.get(ref.host ?? LOCAL_HOST_KEY)?.open ?? null
  return there === null || there.some((each) => names(ref, each))
}

/** The terminal tabs of a layout. */
export const terminalTabs = (layout: PaneLayout): TerminalRef[] =>
  layout.groups.flatMap((group) => group.tabs.filter((ref): ref is TerminalRef => ref.kind === 'terminal'))

/** A terminal with no tab here, as the tree names its row. */
const ROW = 'pterm:'
/** The terminal tab a tree row stands for, or undefined for any other row. */
export const tabOfRow = (id: string, tabs: readonly TerminalRef[]): TerminalRef | undefined =>
  tabs.find((ref) => paneId(ref) === id)
/** The host's id of the terminal a tree row stands for, or null for any other row. */
export const terminalOfRow = (id: string): number | null => (id.startsWith(ROW) ? Number(id.slice(ROW.length)) : null)

/**
 * One host's terminals as rows of the sessions tree, each with the folder it is
 * listed under: those with a tab here, and those with none, which a press opens
 * here. One drawn on its project's page is not listed twice.
 */
export function terminalRows(
  terminals: HostTerminals | undefined,
  tabs: readonly TerminalRef[],
  view: { folderName: (path: string) => string; shown: (tab: string) => TreeSession['shown'] }
): Array<{ folder: string; row: TreeSession }> {
  return (terminals?.open ?? []).flatMap((terminal) => {
    const tab = tabs.find((ref) => terminals !== undefined && shows(ref, terminal, terminals))
    const drawn = terminals?.here.has(terminal.id) === true
    if (tab === undefined && drawn) return []
    const id = tab === undefined ? `${ROW}${String(terminal.id)}` : paneId(tab)
    const from = openedHere(terminal, terminals?.device ?? null, drawn) ? '' : (terminal.openedBy?.name ?? '')
    return [
      {
        folder: terminal.folder,
        row: {
          id,
          label: terminalName(terminal, view.folderName(terminal.folder)),
          state: terminalState(terminal),
          note: [terminalWord(terminal), from].filter(Boolean).join(' · '),
          hint: terminalHint(`Terminal · ${terminal.folder}`, terminal),
          outside: false,
          shown: tab === undefined ? null : view.shown(id),
          plain: true
        }
      }
    ]
  })
}

/**
 * One host's terminals whose program needs the user, each by the pane or the
 * tree row that shows it: its tab, the page of the project it is drawn on, or
 * the row a press opens a tab from.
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

/** A terminal tab's menu while its shell runs: what closing the tab does not do. */
export const terminalTabMenu = (elsewhere: boolean): MenuEntry[] => [
  elsewhere
    ? { kind: 'item', id: END_TERMINAL, label: 'End terminal' }
    : { kind: 'item', id: KEEP_RUNNING, label: 'Close tab, keep running' }
]
