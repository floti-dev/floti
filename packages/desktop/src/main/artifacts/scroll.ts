import type { WebContents, WebFrameMain } from 'electron'
import { artifactOriginOf } from '../../shared/artifacts/origin'
import { SCROLL_TO, SCROLLED } from '../../shared/frameScroll'
import type { ScrolledPart } from '../../shared/ipc'
import { parsePluginOrigin } from '../../shared/plugins/origin'

/** More than any page scrolls at once. */
const MOST_PARTS = 50

/** Runs in the page: every element scrolled, by its place among them all. */
const READ = `[...document.querySelectorAll('*')].flatMap((each, at) => each.scrollTop || each.scrollLeft ? [{ at, top: each.scrollTop, left: each.scrollLeft }] : []).slice(0, ${String(MOST_PARTS)})`
const writeOf = (parts: readonly ScrolledPart[]): string =>
  `for (const { at, top, left } of ${JSON.stringify(parts)}) document.querySelectorAll('*')[at]?.scrollTo({ top, left, behavior: 'instant' })`

/**
 * Runs in the page, once: it says to the window it is in where it is scrolled
 * to each time it was, and goes where that says, as it grows, until it is there
 * or somebody does something in it.
 */
const FOLLOW = `(() => {
  const mark = Symbol.for('floti.scroll')
  if (window[mark]) return
  window[mark] = true
  addEventListener('scrollend', () => parent.postMessage({ type: ${JSON.stringify(SCROLLED)}, parts: ${READ} }, '*'), true)
  addEventListener('message', ({ source, data }) => {
    if (source !== parent || data?.type !== ${JSON.stringify(SCROLL_TO)} || !Array.isArray(data.parts)) return
    let left = data.parts
    const events = ['wheel', 'pointerdown', 'keydown']
    const stop = () => {
      observer.disconnect()
      removeEventListener('load', again, true)
      for (const event of events) removeEventListener(event, stop, true)
    }
    const again = () => {
      const all = document.querySelectorAll('*')
      left = left.filter(({ at, top, left }) => {
        const each = all[at]
        each?.scrollTo({ top, left, behavior: 'instant' })
        return each === undefined || Math.abs(each.scrollTop - top) > 1 || Math.abs(each.scrollLeft - left) > 1
      })
      if (left.length === 0) stop()
    }
    const observer = new MutationObserver(again)
    observer.observe(document, { childList: true, subtree: true, characterData: true })
    addEventListener('load', again, true)
    for (const event of events) addEventListener(event, stop, true)
    again()
  })
})()`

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
 * to another, and its origin is opaque to the window it is in. With `follow` the
 * page, or a plugin's, says so itself from now on (`shared/frameScroll.ts`).
 * Null when none of them has it, or it went meanwhile.
 */
export async function scrollFrame(
  windows: readonly Pick<WebContents, 'mainFrame'>[],
  { url, to, follow = false }: { url: string; to?: ScrolledPart[]; follow?: boolean }
): Promise<ScrolledPart[] | null> {
  if (artifactOriginOf(url) === null && !(follow && parsePluginOrigin(url) !== null)) return null
  try {
    const frames: WebFrameMain[] = windows
      .flatMap(({ mainFrame }) => mainFrame.framesInSubtree)
      .filter((each) => bare(each.url) === bare(url))
    const [frame] = frames
    if (frame === undefined) return null
    if (follow) {
      // Several of a plugin's pages have one address: whichever follows already stays as it is.
      await Promise.all(frames.map((each) => each.executeJavaScript(FOLLOW)))
      return []
    }
    if (to === undefined) return partsOf(await frame.executeJavaScript(READ))
    const parts = partsOf(to)
    await frame.executeJavaScript(writeOf(parts))
    return parts
  } catch {
    return null
  }
}
