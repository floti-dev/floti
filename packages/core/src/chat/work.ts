import type {
  ConversationBlock,
  EarlierWork,
  FileEdit,
  TodoItem
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { within } from './diff'

/** What a conversation came to so far. */
export interface ConversationWork {
  /** What its calls changed in files, oldest first. */
  readonly edits: readonly FileEdit[]
  /** The agent's to-do list as it stands. */
  readonly todos: readonly TodoItem[]
  /** Whether `edits` are all there were: not where the host does not say what came before the blocks here. */
  readonly whole: boolean
}

export const NO_WORK: ConversationWork = { edits: [], todos: [], whole: false }

export interface ChangedFile {
  /** Where it is now, from the session's folder on where it is in it. */
  readonly path: string
  readonly added: number
  readonly removed: number
  readonly deleted: boolean
}

type ToolBlock = Extract<ConversationBlock, { kind: 'tool' }>

/** Whether a call is done and changed files. One is told so once. */
export const hasChanged = (block: ConversationBlock): block is ToolBlock & { edits: FileEdit[] } =>
  block.kind === 'tool' && block.state === 'done' && (block.edits?.length ?? 0) > 0

/** What `blocks` came to, after `before`, which is what those that are not here did. */
export function workOf(blocks: readonly ConversationBlock[], before: EarlierWork, whole: boolean): ConversationWork {
  const latest = blocks.findLast((block) => block.kind === 'tool' && block.state !== 'failed' && (block.todos?.length ?? 0) > 0)
  return {
    edits: [...before.edits, ...blocks.filter(hasChanged).flatMap(({ edits }) => edits)],
    todos: latest?.kind === 'tool' ? (latest.todos ?? []) : before.todos,
    whole
  }
}

/** `next`, or `held` where they say the same. */
export function sameWork(held: ConversationWork, next: ConversationWork): ConversationWork {
  const same = <T>(a: readonly T[], b: readonly T[]) => a.length === b.length && a.every((each, index) => each === b[index])
  return held.whole === next.whole && same(held.edits, next.edits) && same(held.todos, next.todos) ? held : next
}

/**
 * Each file the edits changed, once, the latest first, however its path was
 * written. One that was made here and deleted again is not among them.
 */
export function filesOf(edits: readonly FileEdit[], folder: string | null): readonly ChangedFile[] {
  const windows = folder !== null && /^([a-z]:|[\\/]{2})/i.test(folder)
  const keyOf = (path: string) => (windows ? path.replaceAll('/', '\\').toLowerCase() : path)
  const files = new Map<string, ChangedFile & { readonly made: boolean }>()
  for (const { path, movedTo, change, added, removed } of edits) {
    const from = keyOf(within(path, folder))
    const held = files.get(from)
    files.delete(from)
    const made = held === undefined || held.deleted ? change === 'added' : held.made
    if (change === 'deleted' && made) continue
    const now = within(movedTo ?? path, folder)
    files.delete(keyOf(now))
    files.set(keyOf(now), {
      path: now,
      added: (held?.added ?? 0) + added,
      removed: (held?.removed ?? 0) + removed,
      deleted: change === 'deleted',
      made
    })
  }
  return [...files.values()].reverse().map(({ made: _made, ...file }) => file)
}
