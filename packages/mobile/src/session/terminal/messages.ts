/** What the app tells the terminal's page. */
export type ToPage =
  /** The font, once, in base64. The page draws nothing before it. */
  | { readonly type: 'start'; readonly font: string; readonly motion: boolean }
  /** A screen of its own size begins, empty. */
  | { readonly type: 'begin'; readonly cols: number; readonly rows: number }
  /** What the session wrote, in base64. The page answers `drawn` with its `id`. */
  | { readonly type: 'data'; readonly id: number; readonly bytes: string }
  | { readonly type: 'motion'; readonly on: boolean }
  /** Back to the whole width. */
  | { readonly type: 'fit' }

/** What the page tells the app. */
export type FromPage =
  | { readonly type: 'loaded' }
  | { readonly type: 'drawn'; readonly id: number }
  /** Whether it is zoomed in, past its whole width. */
  | { readonly type: 'zoomed'; readonly on: boolean }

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
  const { type, id, on } = message as Record<string, unknown>
  if (type === 'loaded') return { type }
  if (type === 'drawn' && Number.isSafeInteger(id)) return { type, id: id as number }
  if (type === 'zoomed' && typeof on === 'boolean') return { type, on }
  return null
}
