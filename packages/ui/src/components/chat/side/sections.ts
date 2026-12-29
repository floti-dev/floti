import type { TodoItem } from '@floti/core/chat'
import { counted, groupCapsules, needsYou, type CapsuleGroups } from '../../panels/capsuleGroups'
import type { Capsule, CapsuleAnswer, PageCapsule, PanelState } from '../../panels/types'

/** An artifact the session made. */
export interface SideArtifact {
  readonly id: string
  readonly title: string
  readonly version: number
  readonly isPublic: boolean
  readonly open: boolean
}

/** A web page the session drives. */
export interface SidePage extends PageCapsule {
  readonly open: boolean
}

/** A plugin's page the session or one below it is about. */
export interface SideLinked {
  readonly id: string
  readonly title: string
  readonly note: string | null
  /** The child session it was linked in last, or null. */
  readonly child: string | null
  /** Its plugin's icon, or null. */
  readonly picture: string | null
  readonly open: boolean
}

/** A command, or a server where nothing says which command serves it. */
export interface SideRun {
  readonly key: string
  readonly name: string
  /** The name is a command line or an address, not words. */
  readonly isLine: boolean
  readonly kind: 'command' | 'agent' | 'server'
  readonly state: PanelState
  /** What came of it, where that is not that it runs. */
  readonly says: string | null
  /** How long it has run. */
  readonly age: string | null
  /** The port it serves on, and the session that holds it. */
  readonly port: { readonly session: number; readonly port: number } | null
  /** The session whose panel shows it, or null for one that has none. */
  readonly child: number | null
  /** The file it writes to, or null where that is not known or it has a panel of its own. */
  readonly output: string | null
  readonly open: boolean
}

/** A file the session or one below it changed. */
export interface SideFile {
  /** Names it among the others. */
  readonly key: string
  /** Its path as it is shown. */
  readonly path: string
  readonly added: number
  readonly removed: number
  readonly deleted: boolean
  /** The child session that changed it last, or null. */
  readonly child: string | null
  /** Its edits can be shown: an older host knows only the file. */
  readonly hasEdits: boolean
  readonly open: boolean
}

/** What a session has beside its conversation. */
export interface SideHolds {
  readonly todos: readonly TodoItem[]
  readonly files: readonly SideFile[]
  /** Whether `files` are all there are. */
  readonly allFiles: boolean
  /** How many sessions could not be read, so that `files` may lack some. */
  readonly unread: number
  readonly artifacts: readonly SideArtifact[]
  readonly pages: readonly SidePage[]
  /** The latest linked first. */
  readonly linked: readonly SideLinked[]
  readonly runs: readonly SideRun[]
  readonly children: readonly Capsule[]
  /** The child sessions and commands that wait on the user, the first one first. */
  readonly asks: readonly Capsule[]
}

/** What a side does when something in it is pressed. A file and a child session are opened as the chat opens them. */
export interface SideActs {
  /** Shows what was changed in a file, by its key. */
  onOpenEdits: (file: string) => void
  onAnswer: (child: number, answer: CapsuleAnswer) => void
  onOpenArtifact: (artifact: string) => void
  onOpenPage: (page: number) => void
  onOpenPort: (session: number, port: number) => void
  onOpenLinked: (link: string) => void
  /** Takes the link to a plugin's page away from this session's list. */
  onTakeLinked: (link: string) => void
}

export type SideKind = 'todos' | 'files' | 'pages' | 'runs' | 'children'

/** What each section is of, in the order they stand in: about this session first. What needs the user is over them all. */
const HAS: readonly (readonly [SideKind, (holds: SideHolds) => boolean])[] = [
  ['todos', ({ todos }) => todos.length > 0],
  ['files', ({ files, unread }) => files.length + unread > 0],
  ['pages', ({ artifacts, pages, linked }) => artifacts.length + pages.length + linked.length > 0],
  ['runs', ({ runs }) => runs.length > 0],
  ['children', ({ children }) => children.length > 0]
]

/** The sections there is something for. */
export const sectionsOf = (holds: SideHolds): SideKind[] => HAS.filter(([, has]) => has(holds)).map(([kind]) => kind)

/** The child sessions as their section has them: all of them, but for the finished ones, which are folded. */
export function childRows(children: readonly Capsule[]): Pick<CapsuleGroups, 'rows' | 'finished'> {
  const byId = new Map(children.map((child) => [child.id, child]))
  // One with a panel keeps its row here, marked.
  const { rows, finished } = groupCapsules(children.map((child) => ({ ...child, open: false })))
  const drawn = (each: Capsule): Capsule => ({ ...(byId.get(each.id) ?? each), request: null })
  return { rows: rows.map(drawn), finished: finished.map(drawn) }
}

/** What an item of the one line says of its section. */
export function itemWords(kind: SideKind, holds: SideHolds): string {
  const { todos, files, allFiles, artifacts, pages, linked, runs, children } = holds
  switch (kind) {
    case 'todos':
      return `${String(todos.filter(({ state }) => state === 'done').length)} of ${String(todos.length)} done`
    case 'files':
      return allFiles ? counted(files.length, 'file') : 'Changed files'
    case 'pages':
      return [
        artifacts.length > 0 && counted(artifacts.length, 'artifact'),
        pages.length + linked.length > 0 && counted(pages.length + linked.length, 'page')
      ]
        .filter(Boolean)
        .join(', ')
    case 'runs': {
      const running = runs.filter(isRunning).length
      if (running === 0) return `${String(runs.length)} ${runs.some(({ state }) => state === 'failed') ? 'failed' : 'ended'}`
      if (runs.length === 1 && runs[0]?.port != null) return 'Dev server'
      const failed = runs.filter(({ state }) => state === 'failed').length
      return [`${String(running)} running`, failed > 0 && `${String(failed)} failed`].filter(Boolean).join(', ')
    }
    case 'children':
      return counted(children.length, 'child session')
  }
}

export const isRunning = ({ state }: SideRun): boolean => state !== 'ended' && state !== 'failed' && state !== 'lost'

/** The state an item of the one line is marked with: what most wants a look in its section, or null. */
export function itemState(kind: SideKind, { runs, children }: SideHolds): 'waiting' | 'failed' | 'busy' | null {
  const states = kind === 'children' ? children.map(({ state }) => state) : kind === 'runs' ? runs.map(({ state }) => state) : []
  if (kind === 'children' && children.some(needsYou)) return 'waiting'
  if (states.some((state) => state === 'failed' || state === 'error' || state === 'lost')) return 'failed'
  return kind === 'children' && states.includes('busy') ? 'busy' : null
}
