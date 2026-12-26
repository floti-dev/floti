import type { PaneLayout, TerminalRef } from '@floti/core/types'
import { LOCAL_HOST_KEY, mapTerminals, paneId } from '@floti/core/types'
import type { MenuEntry, TreeSession } from '@floti/ui'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import { KEEP_RUNNING } from './sessionTabMenu'

/**
 * What the window makes of the plain terminals open on each host: what a tab
 * calls one, the rows the sessions tree lists them in, which saved tabs still
 * have theirs, and what closing one does.
 */

/** The terminal tab menu's End terminal, for one another device opened. */
export const END_TERMINAL = 'end-terminal'

const baseName = (path: string): string => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)
const withoutExe = (name: string): string => name.replace(/\.exe$/i, '')

/**
 * The part of a terminal's title that says what runs in it, or null. A shell
 * at its prompt titles its terminal with its own path or with where it is
 * (`C:\\…\\pwsh.exe`, `MINGW64:/c/work`, `me@box: ~`), and Windows' puts its
 * path before the command it runs.
 */
function titleOf({ title, shell }: PlainTerminal): string | null {
  const text = (title ?? '').replace(/^(?:Administrator: )?[a-z]:\\.*?\.exe - /i, '').trim()
  if (text === '' || /^(?:MINGW|MSYS|UCRT|CLANG)\w*:/.test(text) || /^[\w.-]+@[\w.-]+:/.test(text)) return null
  if (/\.exe$/i.test(text) || withoutExe(baseName(text)).toLowerCase() === withoutExe(baseName(shell)).toLowerCase())
    return null
  return text
}

/**
 * What a terminal is called: what runs in it, by the title that program gave
 * or else its own name, and `folder` while the shell is at its prompt.
 */
export function terminalName(terminal: PlainTerminal | undefined, folder: string): string {
  if (terminal === undefined) return folder
  const { running } = terminal
  // Nothing runs, so a title is one the last program left behind.
  if (running !== null && running.length === 0) return folder
  const title = titleOf(terminal)
  if (title !== null) return title
  const program = running?.find((name) => !/^conhost(?:\.exe)?$/i.test(name))
  return program === undefined ? folder : withoutExe(program)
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
          state: null,
          note: from,
          hint: `Terminal · ${terminal.folder}`,
          outside: false,
          shown: tab === undefined ? null : view.shown(id),
          plain: true
        }
      }
    ]
  })
}

/** A terminal tab's menu while its shell runs: what closing the tab does not do. */
export const terminalTabMenu = (elsewhere: boolean): MenuEntry[] => [
  elsewhere
    ? { kind: 'item', id: END_TERMINAL, label: 'End terminal' }
    : { kind: 'item', id: KEEP_RUNNING, label: 'Close tab, keep running' }
]
