import type { TerminalColors } from './look'

/** What the app tells the terminal's page. */
export type ToPage =
  /** The font, once, in base64, and the colours. The page draws nothing before it. */
  | { readonly type: 'start'; readonly font: string; readonly colors: TerminalColors; readonly motion: boolean }
  /** A screen of its own size begins, empty. */
  | { readonly type: 'begin'; readonly cols: number; readonly rows: number }
  /** What the session wrote, in base64. The page answers `drawn` with its `id`. */
  | { readonly type: 'data'; readonly id: number; readonly bytes: string }
  | { readonly type: 'motion'; readonly on: boolean }
  /** Another theme was chosen. */
  | { readonly type: 'colors'; readonly colors: TerminalColors }

/** What the page tells the app. */
export type FromPage =
  | { readonly type: 'loaded' }
  | { readonly type: 'drawn'; readonly id: number }
  /** The largest screen that shows whole at a size to read. Told again when that changes. */
  | { readonly type: 'room'; readonly cols: number; readonly rows: number }
  /** Whether the program asked for its arrow keys in application mode. Told when that changes. */
  | { readonly type: 'arrows'; readonly application: boolean }

/**
 * A message as the page sent it, or null for anything else: what a session
 * writes is drawn in there, so the page is not taken at its word.
 */
export function readFromPage(text: string): FromPage | null {
  if (text.length > 200) return null
  let message: unknown
  try {
    message = JSON.parse(text)
  } catch {
    return null
  }
  if (typeof message !== 'object' || message === null) return null
  const { type, id, cols, rows, application } = message as Record<string, unknown>
  if (type === 'loaded') return { type }
  if (type === 'drawn' && Number.isSafeInteger(id)) return { type, id: id as number }
  if (type === 'room' && isLength(cols) && isLength(rows)) return { type, cols, rows }
  if (type === 'arrows' && typeof application === 'boolean') return { type, application }
  return null
}

/** A number of columns or rows a phone could show. */
const isLength = (value: unknown): value is number => Number.isInteger(value) && Number(value) >= 1 && Number(value) <= 500
