import { panelWindowName } from './panels/panelWindowNames'
import { floatsOver, overlayOpen, subscribeFloating, subscribeOverlay, type PageHole } from '@floti/ui'

/**
 * Whether each web page's native view paints, and what is in its place while
 * it does not.
 *
 * A page's pane says where its hole is (`place`) and the window says whether
 * the page is on show (`show`). A view paints over all of the window's DOM, so
 * a page on show stands down while anything is over it: a dialog or a menu
 * (`overlay.ts`) or a drag (`suppress`) covers every page, and something
 * floating (`floating.ts`) the pages it lies over. The others run on.
 *
 * **A view that stands down leaves a still of itself behind.** The page is
 * captured, the picture is painted in the hole, and only then does the view
 * go; coming back, the view returns first and the picture lingers under it
 * until the page has painted over it. Without one, a menu opened over an empty
 * hole.
 */

/** The longest a view stays up over something newly drawn, waiting for its still. */
const STILL_WAIT_MS = 250
/** How long a page's size rests before a covered one has its still taken anew: longer than a view takes to go down. */
const STILL_AGAIN_MS = 300
/** How long a still stays under a view that has just come back, so nothing flashes between them. */
const STILL_LINGER_MS = 200

export type Stills = ReadonlyMap<number, string>
export const NO_STILLS: Stills = new Map()

/**
 * Why every view is off the screen: a panel being dragged, or a pane divider
 * being dragged.
 */
export type SuppressReason = 'tab-drag' | 'pane-resize'

export interface PageCoversDeps {
  send: (bounds: PageHole & { id: number; visible: boolean; window?: string }) => void
  /** A picture of the page, or null when there is none to be had. */
  capture: (id: number) => Promise<string | null>
  onStills: (stills: Stills) => void
}

export interface PageCovers {
  /** `view` is the window it is in, Floti's without one: only what is drawn there lies over it. */
  place: (id: number, rect: PageHole, showing: boolean, view?: Window) => void
  /** Says a page went on show or off it. The last rectangle is kept, so it comes back where it was. */
  show: (id: number, showing: boolean) => void
  suppress: (reason: SuppressReason, on: boolean) => void
  /** The page is closed. */
  forget: (id: number) => void
  /** Follows what is drawn over the pages until the function returned is called, which also drops every timer. */
  follow: () => () => void
}

interface Page {
  rect: PageHole
  /** The window it is in. */
  within: Window
  showing: boolean
  /** Up, on its way down behind its still, or down. */
  view: 'up' | 'going' | 'down'
  /**
   * Counts the times it was covered or uncovered, so a capture that comes back
   * after the cover has gone, or after a newer one, knows it is stale.
   */
  turn: number
  /** Counts its sizes, so a still is taken anew only for the last of them. */
  size: number
}

/** A picture decoded before it is drawn, so the frame it is first painted in already has it. */
function decoded(url: string): Promise<void> {
  const image = new Image()
  image.src = url
  return typeof image.decode === 'function' ? image.decode().catch(() => undefined) : Promise.resolve()
}

/** After `count` frames have been drawn. */
function frames(count: number): Promise<void> {
  return new Promise((resolve) => {
    const step = (left: number): void => {
      if (left === 0) resolve()
      else requestAnimationFrame(() => step(left - 1))
    }
    step(count)
  })
}

export function createPageCovers({ send, capture, onStills }: PageCoversDeps): PageCovers {
  const pages = new Map<number, Page>()
  const suppressed = new Set<SuppressReason>()
  const timers = new Set<ReturnType<typeof setTimeout>>()
  let stills: Stills = NO_STILLS

  const later = (run: () => void, ms: number): void => {
    const timer = setTimeout(() => {
      timers.delete(timer)
      run()
    }, ms)
    timers.add(timer)
  }

  const setStill = (id: number, still: string | null): void => {
    if ((stills.get(id) ?? null) === still) return
    const next = new Map(stills)
    if (still === null) next.delete(id)
    else next.set(id, still)
    stills = next
    onStills(stills)
  }

  const push = (id: number, page: Page): void => {
    const window = panelWindowName(page.within)
    send({
      id,
      ...page.rect,
      visible: page.showing && page.view !== 'down',
      ...(window === undefined ? {} : { window })
    })
  }

  /** A drag is of Floti's own window. */
  const covered = (id: number, page: Page): boolean =>
    (suppressed.size > 0 && panelWindowName(page.within) === undefined) ||
    overlayOpen(page.within) ||
    floatsOver(page.rect, id, page.within)

  /** Paints the page's still, and says whether the cover it was taken for still holds. */
  const paint = async (id: number, page: Page, turn: number): Promise<boolean> => {
    const still = await capture(id).catch(() => null)
    if (still !== null) await decoded(still)
    if (page.turn !== turn) return false
    if (still !== null && page.showing) setStill(id, still)
    return true
  }

  const standDown = (id: number, page: Page): void => {
    const turn = ++page.turn
    page.view = 'going'
    const down = (): void => {
      if (page.turn !== turn || page.view === 'down') return
      page.view = 'down'
      push(id, page)
    }
    // A page that will not be captured still gets out of the way.
    later(down, STILL_WAIT_MS)
    void paint(id, page, turn).then(async (holds) => {
      if (!holds) return
      await frames(2)
      down()
    })
  }

  /** On its way onto the screen under something already there: never painted over it, and its still follows. */
  const appearUnder = (id: number, page: Page): void => {
    page.view = 'down'
    push(id, page)
    void paint(id, page, ++page.turn)
  }

  /** A covered page that got another size: its still is of the old one, stretched, until it is taken again. */
  const retake = (id: number, page: Page): void => {
    const size = ++page.size
    later(() => {
      if (page.size === size && page.view === 'down' && page.showing) void paint(id, page, ++page.turn)
    }, STILL_AGAIN_MS)
  }

  const settle = (id: number, page: Page): void => {
    if (covered(id, page)) {
      if (page.view !== 'up') return
      if (page.showing) standDown(id, page)
      else page.view = 'down'
      return
    }
    if (page.view === 'up') return
    page.view = 'up'
    const turn = ++page.turn
    push(id, page)
    later(() => {
      if (page.turn === turn) setStill(id, null)
    }, STILL_LINGER_MS)
  }
  const settleAll = (): void => {
    for (const [id, page] of pages) settle(id, page)
  }

  const place = (id: number, rect: PageHole, showing: boolean, within: Window = window): void => {
    let page = pages.get(id)
    const appears = showing && page?.showing !== true
    const isResized = page !== undefined && (page.rect.width !== rect.width || page.rect.height !== rect.height)
    if (page === undefined) pages.set(id, (page = { rect, within, showing, view: 'up', turn: 0, size: 0 }))
    page.rect = rect
    page.within = within
    page.showing = showing
    if (isResized) retake(id, page)
    if (appears && covered(id, page)) {
      appearUnder(id, page)
      return
    }
    push(id, page)
    // What floats stays where it is while a page moves under it, or out.
    settle(id, page)
  }

  return {
    place,
    show: (id, showing) => {
      const page = pages.get(id)
      if (page !== undefined && page.showing !== showing) place(id, page.rect, showing, page.within)
    },
    suppress: (reason, on) => {
      if (suppressed.has(reason) === on) return
      if (on) suppressed.add(reason)
      else suppressed.delete(reason)
      settleAll()
    },
    forget: (id) => {
      const page = pages.get(id)
      if (page !== undefined) page.turn++
      pages.delete(id)
      setStill(id, null)
    },
    follow: () => {
      const offs = [subscribeOverlay(settleAll), subscribeFloating(settleAll)]
      return () => {
        for (const off of offs) off()
        for (const timer of timers) clearTimeout(timer)
        timers.clear()
        for (const page of pages.values()) {
          page.turn++
          if (page.view === 'going') page.view = 'up'
        }
      }
    }
  }
}
