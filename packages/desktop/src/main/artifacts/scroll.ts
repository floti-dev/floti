import type { WebContents, WebFrameMain } from 'electron'
import { artifactOriginOf } from '../../shared/artifacts/origin'
import type { ScrolledPart } from '../../shared/ipc'

/** More than any page scrolls at once. */
const MOST_PARTS = 50

/** Runs in the page: every element scrolled, by its place among them all. */
const READ = `[...document.querySelectorAll('*')].flatMap((each, at) => each.scrollTop || each.scrollLeft ? [{ at, top: each.scrollTop, left: each.scrollLeft }] : []).slice(0, ${String(MOST_PARTS)})`
const writeOf = (parts: readonly ScrolledPart[]): string =>
  `for (const { at, top, left } of ${JSON.stringify(parts)}) document.querySelectorAll('*')[at]?.scrollTo({ top, left, behavior: 'instant' })`

/** What says it is where something is scrolled to, and no more of it than that: a page may answer anything. */
function partsOf(value: unknown): ScrolledPart[] {
  if (!Array.isArray(value)) return []
  return (value as unknown[]).slice(0, MOST_PARTS).flatMap((each) => {
    if (typeof each !== 'object' || each === null) return []
    const { at, top, left } = each as Record<string, unknown>
    return Number.isInteger(at) && Number.isFinite(top) && Number.isFinite(left) ? [{ at: at as number, top: top as number, left: left as number }] : []
  })
}

const bare = (url: string): string => url.split('#')[0]!

/**
 * Where the artifact's page at `url` is scrolled to in these windows, or, given
 * `to`, puts it there. A frame loads again as its panel goes from one window
 * to another, and its origin is opaque to the window it is in. Null when none
 * of them has it, or it went meanwhile.
 */
export async function scrollFrame(
  windows: readonly Pick<WebContents, 'mainFrame'>[],
  { url, to }: { url: string; to?: ScrolledPart[] }
): Promise<ScrolledPart[] | null> {
  if (artifactOriginOf(url) === null) return null
  try {
    const frame: WebFrameMain | undefined = windows
      .flatMap(({ mainFrame }) => mainFrame.framesInSubtree)
      .find((each) => bare(each.url) === bare(url))
    if (frame === undefined) return null
    if (to === undefined) return partsOf(await frame.executeJavaScript(READ))
    const parts = partsOf(to)
    await frame.executeJavaScript(writeOf(parts))
    return parts
  } catch {
    return null
  }
}
