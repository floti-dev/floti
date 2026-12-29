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
export function withChanges(held: ChangedFiles, { files, gone, whole }: ChangedFilesEvent): ChangedFiles {
  const replaced = new Set([...gone, ...files.map(({ path }) => path)])
  return { files: [...files, ...held.files.filter(({ path }) => !replaced.has(path))].sort((a, b) => b.at - a.at), whole }
}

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

  constructor(ask: (before: string | undefined, limit: number) => Promise<FileEditsPage>) {
    this.#ask = ask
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
    if (earlier) this.#set({ readsEarlier: true })
    try {
      this.#take(await this.#ask(earlier ? this.#earlier : undefined, PAGE), earlier)
    } catch (error) {
      this.#set({ state: this.#view.get().state === 'ready' ? 'ready' : 'failed', trouble: error instanceof Error ? error.message : String(error) })
    }
    this.#set({ readsEarlier: false })
    this.#reads = false
    if (this.#again) {
      this.#again = false
      this.read()
    }
  }

  #take(page: FileEditsPage, earlier: boolean): void {
    const held = this.#view.get()
    const known = new Set(held.edits.map(({ id }) => id))
    const leadsOn = !earlier && page.edits.some(({ id }) => known.has(id))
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
