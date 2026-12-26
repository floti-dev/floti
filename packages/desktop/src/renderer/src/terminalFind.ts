import { SearchAddon, type ISearchOptions } from '@xterm/addon-search'
import type { Terminal } from '@xterm/xterm'

/** Where a search stands: which match is in front, from 0, and how many there are. */
export interface FindResults {
  at: number
  count: number
}

const NOTHING_FOUND: FindResults = { at: 0, count: 0 }

/**
 * Finding text in a terminal and the lines above it.
 *
 * Only the main screen has lines above it. A program on the alternate screen
 * (an editor, a full-screen agent) keeps its own history and finds in it
 * itself, so there the bar does not open, and one that is open closes.
 */
export interface TerminalFind {
  /**
   * Opens the bar, or puts the keyboard in one that is open. False where there
   * is no history to search, and where nothing draws a bar (`subscribe`), as in
   * a child's card, which is too small for one.
   */
  open(): boolean
  close(): void
  /** How often the bar was asked for since it last closed: 0 while it is closed. */
  asked(): number
  results(): FindResults
  /** Finds `text` as it is typed: its newest match, or the one in front while it still fits. */
  search(text: string): void
  /** Goes to the next match of `text` down, or the one before it up. */
  step(text: string, step: 1 | -1): void
  /** Calls `listener` whenever `asked` or `results` changes; returns the stop. */
  subscribe(listener: () => void): () => void
  dispose(): void
}

/** How matches are drawn on the terminal's own fixed ground. */
const MATCHES: ISearchOptions = {
  decorations: {
    matchBackground: '#4a4327',
    matchOverviewRuler: '#8a7a3a',
    activeMatchBackground: '#8a6d1f',
    activeMatchColorOverviewRuler: '#e0b84a'
  }
}

export function createTerminalFind(term: Terminal): TerminalFind {
  const listeners = new Set<() => void>()
  let search: SearchAddon | null = null
  let asked = 0
  let results = NOTHING_FOUND
  /** Whether what is selected may be a match rather than the user's own selection. */
  let selects = false
  const changed = (): void => {
    for (const listener of [...listeners]) listener()
  }
  // Made with the first search: most terminals are never searched.
  const addon = (): SearchAddon => {
    if (search !== null) return search
    search = new SearchAddon()
    term.loadAddon(search)
    search.onDidChangeResults(({ resultIndex, resultCount }) => {
      results = { at: Math.max(resultIndex, 0), count: resultCount }
      changed()
    })
    return search
  }
  const clear = (): void => {
    search?.clearDecorations()
    // A match left selected would take the next Ctrl+C for a copy.
    if (selects) term.clearSelection()
    selects = false
    results = NOTHING_FOUND
  }
  const close = (): void => {
    if (asked === 0) return
    asked = 0
    clear()
    changed()
  }
  const screens = term.buffer.onBufferChange((buffer) => {
    if (buffer.type === 'alternate') close()
  })
  return {
    open: () => {
      if (term.buffer.active.type === 'alternate' || listeners.size === 0) return false
      asked++
      changed()
      return true
    },
    close,
    asked: () => asked,
    results: () => results,
    search: (text) => {
      if (text !== '') {
        selects = true
        addon().findPrevious(text, MATCHES)
        return
      }
      clear()
      changed()
    },
    step: (text, step) => {
      if (text === '') return
      selects = true
      if (step === 1) addon().findNext(text, MATCHES)
      else addon().findPrevious(text, MATCHES)
    },
    subscribe: (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    dispose: () => {
      listeners.clear()
      screens.dispose()
    }
  }
}
