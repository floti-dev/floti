import type { Kept } from './files'

/** What the phone knows of a page's files as its screen is drawn. */
export interface Known {
  /** The host has listed the plugin on the connection there is. */
  readonly current: boolean
  /** The plugin's, as last listed. */
  readonly contentHash: string | undefined
  readonly revision: number
  /** What the phone keeps, or undefined until that is read. */
  readonly kept: Kept | null | undefined
  /** A call of the page failed because the host was away. */
  readonly failed: boolean
}

/** A page as it was opened. Another `turn` is the page loaded again. */
export interface Opening {
  readonly turn: number
  /** The files it is made of. */
  readonly version: string
  /** What `PageFiles.read` asks for: null where only what is kept can answer. */
  readonly contentHash: string | null | undefined
  /** It was opened without its host. */
  readonly away: boolean
}

/**
 * How the page is open now, given how it was, or null while it cannot be: a
 * page is loaded again when its files changed, and when it was opened without
 * its host and could not do what it tried.
 */
export function openingOf(before: Opening | null, known: Known): Opening | null {
  const { current, contentHash, revision, kept, failed } = known
  const turn = (before?.turn ?? 0) + 1
  if (!current) {
    if (before || !kept) return before
    return { turn, version: kept.contentHash, contentHash: null, away: true }
  }
  const version = contentHash ?? `revision ${revision}`
  if (before?.version === version) {
    if (!before.away) return before
    if (!failed) return { turn: before.turn, version, contentHash, away: false }
  }
  return { turn, version, contentHash, away: false }
}

/** The page loaded again, as the user asked. */
export function openAgain(before: Opening | null, known: Known): Opening | null {
  const opening = openingOf(null, known)
  return opening ? { ...opening, turn: (before?.turn ?? 0) + 1 } : before && { ...before, turn: before.turn + 1 }
}
