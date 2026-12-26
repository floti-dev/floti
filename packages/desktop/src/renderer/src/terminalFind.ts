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
  /** Opens the bar, or puts the keyboard in one that is open. False where there is no history to search. */
  open(): boolean
  close(): void
  /** How often the bar was asked for since it last closed: 0 while it is closed. */
  asked(): number
  results(): FindResults
  /** Goes to the next match of `text`, or the one before. `typing` keeps to the match in front while it still fits. */
  step(text: string, step: 1 | -1, typing?: boolean): void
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
      if (term.buffer.active.type === 'alternate') return false
      asked++
      changed()
      return true
    },
    close,
    asked: () => asked,
    results: () => results,
    step: (text, step, typing = false) => {
      if (text === '') {
        clear()
        changed()
        return
      }
      if (step === 1) addon().findNext(text, { ...MATCHES, incremental: typing })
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
