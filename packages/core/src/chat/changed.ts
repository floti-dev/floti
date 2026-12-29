import type {
  ChangedFile,
  ChangedFiles,
  ChangedFilesEvent,
  FileEditsPage,
  RecordedEdit
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Store } from './host'
import { samePath } from './paths'
import { Cell } from './store'

/** `held` with what became of it, the latest changed first. */
export function withChanges(held: ChangedFiles, { files, gone, whole, unread }: ChangedFilesEvent): ChangedFiles {
  const replaced = new Set([...gone, ...files.map(({ path }) => path)])
  return { files: [...files, ...held.files.filter(({ path }) => !replaced.has(path))].sort((a, b) => b.at - a.at), whole, unread }
}

/** What stands beside a list that lacks what `unread` sessions changed, or null where it lacks nothing. */
export const unreadSaid = (unread: number): string | null =>
  unread === 0 ? null : `${unread === 1 ? '1 session' : `${String(unread)} sessions`} couldn’t be read`

/** The file of `files` at `path`, which may be said in the worktree it was changed in. */
export const changedAtPath = (files: readonly ChangedFile[], path: string): ChangedFile | undefined =>
  files.find((file) => samePath(file.path, path) || (file.file !== undefined && samePath(file.file, path)))

/** How many edits of a file are read at once. */
const PAGE = 20

export interface FileEditsView {
  /** The latest first. */
  readonly edits: readonly RecordedEdit[]
  /** `reading`: nothing is known yet. */
  readonly state: 'reading' | 'ready' | 'failed'
  readonly hasEarlier: boolean
  readonly readsEarlier: boolean
  /** How many edits the agents' records no longer hold. */
  readonly lost: number
  /** Why the last read failed, or null. */
  readonly trouble: string | null
}

/** The edits sessions made to one file, read a page at a time. */
export class FileEdits {
  readonly #view = new Cell<FileEditsView>({ edits: [], state: 'reading', hasEarlier: false, readsEarlier: false, lost: 0, trouble: null })
  readonly view: Store<FileEditsView> = this.#view
  readonly #ask: (before: string | undefined, limit: number) => Promise<FileEditsPage>
  /** Names the edits before those here. */
  #earlier: string | undefined
  #reads = false
  #again = false
  /** The list was told again while a read was on its way. */
  #isToldSince = false
  /** What the list said of the file at the last read, and which records it was read from. */
  #says: string | null = null
  #from = ''
  /** The records may hold edits from between those here. */
  #isAnew = false

  constructor(ask: (before: string | undefined, limit: number) => Promise<FileEditsPage>) {
    this.#ask = ask
  }

  /**
   * Reads the edits as `changed`, the list that has the file at `path`, tells
   * of them: again when it says something else of the file, and when it is
   * told again after a read failed, as it is once the host is back.
   */
  follow(changed: ChangedFiles, path: string): void {
    const file = changedAtPath(changed.files, path)
    const from = `${String(changed.whole)} ${String(changed.unread)}`
    const says = JSON.stringify([file?.at, file?.added, file?.removed, from])
    if (says === this.#says) {
      if (this.#reads) this.#isToldSince = true
      else if (this.#view.get().trouble !== null) this.read()
      return
    }
    this.#isAnew ||= !changed.whole || from !== this.#from
    this.#says = says
    this.#from = from
    this.read()
  }

  /** Reads the latest edits. Those here stay where they lead on to them. */
  read(): void {
    if (this.#reads) this.#again = true
    else void this.#read(false)
  }

  showEarlier(): void {
    if (!this.#reads && this.#earlier !== undefined) void this.#read(true)
  }

  async #read(earlier: boolean): Promise<void> {
    this.#reads = true
    this.#isToldSince = false
    if (earlier) this.#set({ readsEarlier: true })
    const isAnew = !earlier && this.#isAnew
    if (isAnew) this.#isAnew = false
    const limit = isAnew ? Math.max(PAGE, this.#view.get().edits.length) : PAGE
    try {
      this.#take(await this.#ask(earlier ? this.#earlier : undefined, limit), earlier, isAnew)
    } catch (error) {
      this.#isAnew ||= isAnew
      this.#again ||= this.#isToldSince
      this.#set({ state: this.#view.get().state === 'ready' ? 'ready' : 'failed', trouble: error instanceof Error ? error.message : String(error) })
    }
    this.#set({ readsEarlier: false })
    this.#reads = false
    if (this.#again) {
      this.#again = false
      this.read()
    }
  }

  #take(page: FileEditsPage, earlier: boolean, isAnew: boolean): void {
    const held = this.#view.get()
    const known = new Set(held.edits.map(({ id }) => id))
    const leadsOn = !earlier && !isAnew && page.edits.some(({ id }) => known.has(id))
    if (!leadsOn) this.#earlier = page.earlier
    this.#set({
      state: 'ready',
      trouble: null,
      edits: earlier ? [...held.edits, ...page.edits] : leadsOn ? [...page.edits.filter(({ id }) => !known.has(id)), ...held.edits] : page.edits,
      hasEarlier: this.#earlier !== undefined,
      lost: earlier ? held.lost + page.lost : leadsOn ? held.lost : page.lost
    })
  }

  #set(now: Partial<FileEditsView>): void {
    this.#view.set({ ...this.#view.get(), ...now })
  }
}
