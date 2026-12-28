import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { BrowserSuggestions } from '@floti/core/types'
import type { ConsoleEntry, MenuLayerPort, PageHole } from '@floti/ui'
import type {
  BrowserAvailability,
  BrowserLayerClosed,
  BrowserLayerContent,
  BrowserLayerRect,
  BrowserShare,
  BrowserState,
  BrowserWidth
} from '../../../shared/ipc'
import { desktop } from './bridge'
import { createPageCovers, NO_STILLS, type Stills, type SuppressReason } from './pageCovers'
import { lookOfDocument } from './theme'

/**
 * The window's half of the browser pane.
 *
 * There is almost nothing here, and that is the shape rather than an accident:
 * every browser view is a `WebContentsView` the main process owns, so this hook
 * holds a mirror of what main last said and a route to ask it for something. It
 * is the same relationship `useSessions` has to the pty host.
 *
 * Each page is a panel (`usePagePanels.ts`). Main says where a page that the
 * window did not ask for came from (`browser:opened`).
 *
 * Any number of pages can be on screen, each where its own panel says
 * (`sendBounds`). Whether each one's view paints there, and the still left in
 * its place while it does not, is `pageCovers.ts`.
 */

/** Closed pages Ctrl+Shift+T can bring back, newest last. */
const CLOSED_PAGES_MAX = 25

/** The icons with one page's set, or (`null`) dropped. The same map when that changes nothing. */
function withIcon(icons: ReadonlyMap<number, string>, id: number, icon: string | null): ReadonlyMap<number, string> {
  if ((icons.get(id) ?? null) === icon) return icons
  const next = new Map(icons)
  if (icon === null) next.delete(id)
  else next.set(id, icon)
  return next
}

const withoutPage = (openings: ReadonlyMap<number, PageOpening>, id: number): ReadonlyMap<number, PageOpening> =>
  openings.has(id) ? new Map([...openings].filter(([each]) => each !== id)) : openings

/** What the open menu layer does with what the layer reports. */
interface LayerHandlers {
  pick?: (id: string) => void
  row?: (index: number) => void
  hover?: (index: number) => void
  closed: (why: BrowserLayerClosed) => void
}

/** How a page came that the window did not ask for. */
export interface PageOpening {
  /** The page that opened it, or null for a session's. */
  from: number | null
  /** Whether the keyboard stays where it is. */
  background: boolean
}

export interface BrowserPanesState {
  /** Every live view, keyed by id. Adopted from main on mount. */
  views: Map<number, BrowserState>
  /** How the pages came that the window did not ask for. */
  openings: ReadonlyMap<number, PageOpening>
  /**
   * The page closed last, opened again: Ctrl+Shift+T. Its address comes back,
   * not its history, held to an agent's reach if it was. Null when none is left to bring back.
   */
  reopen: () => Promise<BrowserState | null>
  /** A picture of each page whose view is standing down for something drawn over it. */
  stills: Stills
  entries: Map<number, ConsoleEntry[]>
  /** Each page's icon as a `data:` URL, for those that have one (`browser:favicon`). */
  icons: ReadonlyMap<number, string>
  open: (request: { url?: string; project?: string | null; forAgent?: boolean; was?: number }) => Promise<BrowserState | null>
  close: (id: number) => void
  /**
   * Send a page somewhere. Settles once main has answered and its state is
   * held here - for the address bar, which keeps what was entered until then.
   */
  navigate: (id: number, input: string) => Promise<void>
  back: (id: number) => void
  forward: (id: number) => void
  reload: (id: number, hard: boolean) => void
  /** Stop the page's load. Main announces the state it leaves. */
  stop: (id: number) => void
  devtools: (id: number) => void
  find: (id: number, query: string, forward: boolean) => void
  stopFind: (id: number) => void
  zoom: (id: number, level: number) => void
  width: (id: number, width: BrowserWidth) => void
  clearStorage: (id: number) => void
  /** The sessions a page can be shared with now. Asked as the Share menu opens. */
  shareTargets: () => Promise<BrowserShare[]>
  /** Let a session read and drive a page, or (`null`) take it back. */
  share: (id: number, session: number | null) => void
  evaluate: (id: number, source: string) => Promise<{ ok: boolean; value: string; error: string | null }>
  /** Report where the placeholder is, in the window `view` if that is not Floti's. `showing` is the caller's half of "visible". */
  sendBounds: (id: number, hole: PageHole, showing: boolean, view?: Window) => void
  /**
   * Whether this page is on show.
   *
   * Separate from `sendBounds` because showing another session does not move anything:
   * the panel that was showing is unmounted, so it will never report a rectangle
   * again, and the view has to be told to stand down by something that is still
   * rendering. The last rectangle is kept, so coming back to it puts the
   * page straight back where it was rather than at nothing.
   */
  setShowing: (id: number, showing: boolean) => void
  /**
   * Take every view off the screen, whatever the panes last said, for one
   * `reason` - until that reason says it is over.
   *
   * A panel's drag and a notice: the cases that cannot be expressed as a
   * bounds report, because nothing resizes and so nothing re-measures. Each
   * reason is held on its own, so one reason ending never ends another that
   * is still running.
   */
  setSuppressed: (reason: SuppressReason, suppressed: boolean) => void
  /** Says a panel divider was pressed, or that its drag is over: until then the mouse over a page is the divider's. */
  setDividerHeld: (held: boolean) => void
  /**
   * The address bar's suggestions for what is typed, from the history main
   * keeps. Nothing leaves the machine; the answer names the text it is for.
   */
  suggest: (text: string) => Promise<BrowserSuggestions>
  /** Forget one page from the history: Shift+Delete on a suggestion. */
  forget: (url: string) => void
  /** Forget the whole history: the More menu's Clear browsing history. */
  clearHistory: () => void
  /**
   * The browser's menu layer (`main/menuLayer.ts`): where the bar's menus and
   * the address suggestions are drawn, over the live page, rather than in the
   * window behind a still of it. One open at a time; opening one forgets the
   * last one's callbacks.
   */
  menuLayer: MenuLayerPort
  /** The menu layer over a panel window, by its name; Floti's window's without one. */
  menuLayerIn: (window: string | undefined) => MenuLayerPort
  /** The last problem `browser:open` refused with. */
  error: string | null
  dismissError: () => void
  /**
   * Whether the pane runs in this desktop, asked once: off without Chromium's
   * sandbox, when a panel shows how to turn it on instead of a page.
   * Available until main has answered.
   */
  availability: BrowserAvailability
}

const AVAILABLE: BrowserAvailability = { available: true }

export function useBrowsers(): BrowserPanesState {
  const [views, setViews] = useState<Map<number, BrowserState>>(() => new Map())
  const [entries, setEntries] = useState<Map<number, ConsoleEntry[]>>(() => new Map())
  const [icons, setIcons] = useState<ReadonlyMap<number, string>>(() => new Map())
  const [error, setError] = useState<string | null>(null)
  const [availability, setAvailability] = useState<BrowserAvailability>(AVAILABLE)
  const [openings, setOpenings] = useState<ReadonlyMap<number, PageOpening>>(() => new Map())
  const [stills, setStills] = useState<Stills>(NO_STILLS)
  /** The pages as of the last render, for `close`: read as state, it would be made anew with every page title. */
  const latest = useRef(views)
  useLayoutEffect(() => {
    latest.current = views
  }, [views])
  /** Pages the window closed, for Ctrl+Shift+T. */
  const closedPages = useRef<Array<{ url: string; project: string | null; forAgent?: true }>>([])

  /** Made once, like the views it speaks for; nothing renders from it but the stills. */
  const [covers] = useState(() =>
    createPageCovers({
      send: (bounds) => desktop.send('browser:bounds', bounds),
      capture: (id) => desktop.invoke('browser:snapshot', { id }),
      onStills: setStills
    })
  )
  useEffect(() => covers.follow(), [covers])

  // Decided once in main, at start, so asked once.
  useEffect(() => {
    void desktop.invoke('browser:availability').then(setAvailability, () => undefined)
  }, [])

  // Adopt whatever main is already holding. A renderer reload - dev HMR, or a
  // render process that died - leaves views with no panel.
  useEffect(() => {
    void desktop
      .invoke('browser:state', {})
      .then((states) => {
        if (states.length === 0) return
        setViews(new Map(states.map((state) => [state.id, state])))
      })
      .catch(() => undefined)
  }, [])

  useEffect(() => {
    const offChanged = desktop.on('browser:changed', (state) => {
      setViews((current) => new Map(current).set(state.id, state))
    })
    const offOpened = desktop.on('browser:opened', ({ state, after, background }) => {
      setViews((current) => new Map(current).set(state.id, state))
      setOpenings((current) => new Map(current).set(state.id, { from: after, background }))
    })
    const offClosed = desktop.on('browser:closed', ({ id }) => {
      setViews((current) => {
        const next = new Map(current)
        next.delete(id)
        return next
      })
      setOpenings((current) => withoutPage(current, id))
      setIcons((current) => withIcon(current, id, null))
      covers.forget(id)
    })
    const offFavicon = desktop.on('browser:favicon', ({ id, icon }) => {
      setIcons((current) => withIcon(current, id, icon))
    })
    const offLogged = desktop.on('browser:logged', ({ id, entry }) => {
      setEntries((current) => {
        const next = new Map(current)
        // The window keeps the tail. Main holds the whole ring (1000 per view)
        // and answers `browser:console` with it, so nothing is lost by the
        // window being cheaper than the buffer behind it.
        next.set(id, [...(current.get(id) ?? []).slice(-499), entry])
        return next
      })
    })
    return () => {
      offChanged()
      offOpened()
      offClosed()
      offLogged()
      offFavicon()
    }
  }, [covers])

  /** A page asked for from the window, which opens its panel. */
  const open = useCallback(
    async (request: { url?: string; project?: string | null; forAgent?: boolean; was?: number }): Promise<BrowserState | null> => {
      let answer: { state: BrowserState | null; problem: string | null }
      try {
        answer = await desktop.invoke('browser:open', request)
      } catch (err) {
        // No page was made, so there is no problem line to write on: this is the
        // one browser failure that has to go somewhere else, and `error` is
        // where the cap's refusal already goes.
        setError(`Floti could not open the web page: ${err instanceof Error ? err.message : String(err)}`)
        return null
      }
      if (answer.state !== null) {
        setViews((current) => new Map(current).set(answer.state!.id, answer.state!))
        // Whatever main already has for this view - a `window.open` page, or one
        // adopted after a reload - rather than an empty panel.
        void desktop
          .invoke('browser:console', { id: answer.state.id })
          .then((lines) => {
            setEntries((current) => new Map(current).set(answer.state!.id, lines))
          })
          .catch(() => undefined)
      } else if (answer.problem !== null) {
        setError(answer.problem)
      }
      return answer.state
    },
    []
  )

  const remember = useCallback((state: BrowserState | null): void => {
    if (state === null) return
    setViews((current) => new Map(current).set(state.id, state))
  }, [])

  /**
   * What a browser call that **failed** does, instead of nothing.
   *
   * Every one of these used to end `.catch(() => undefined)`, and that turned
   * out to be half of a bug report: a fault in the main process left the pane
   * blank, refusing every address, with no error anywhere and nothing in the
   * console. The fault itself is fixed in `browser.ts`; this is the part that
   * says a rejection may not be invisible again.
   *
   * It lands on the page's own problem line - the one `BrowserPane` already
   * paints above the page - because that is where somebody looking at the page
   * that failed is already looking. It is a local patch over the mirror rather
   * than a second kind of state: the next `browser:changed` from main replaces
   * it, which is right, since main is the side that knows when the trouble is
   * over.
   */
  const failed = useCallback(
    (id: number, doing: string) =>
      (err: unknown): void => {
        const detail = err instanceof Error ? err.message : String(err)
        setViews((current) => {
          const view = current.get(id)
          if (view === undefined) return current
          return new Map(current).set(id, {
            ...view,
            problem: `Floti could not ${doing} this page: ${detail}`
          })
        })
      },
    []
  )

  /**
   * A page the window closes: its panel's close button, Ctrl+W, or the next
   * page opened in its place. Remembered for Ctrl+Shift+T unless it never went
   * anywhere. A page main closes - one that closed itself, an agent's, one
   * whose process died - arrives on `browser:closed` and is not brought back.
   */
  const close = useCallback((id: number) => {
    const page = latest.current.get(id)
    if (page !== undefined && page.url !== '' && page.url !== 'about:blank') {
      closedPages.current.push({ url: page.url, project: page.project, ...(page.held && { forAgent: true }) })
      if (closedPages.current.length > CLOSED_PAGES_MAX) closedPages.current.shift()
    }
    void desktop.invoke('browser:close', { id }).catch(() => undefined) // the page is gone from this map either way
    setViews((current) => {
      const next = new Map(current)
      next.delete(id)
      return next
    })
    setEntries((current) => {
      const next = new Map(current)
      next.delete(id)
      return next
    })
    setIcons((current) => withIcon(current, id, null))
    setOpenings((current) => withoutPage(current, id))
    covers.forget(id)
  }, [covers])

  const reopen = useCallback(async (): Promise<BrowserState | null> => {
    const last = closedPages.current.pop()
    if (last === undefined) return null
    return open(last)
  }, [open])

  const navigate = useCallback(
    (id: number, input: string): Promise<void> =>
      desktop
        .invoke('browser:navigate', { id, input })
        .then(remember)
        .catch(failed(id, 'navigate')),
    [remember, failed]
  )

  const back = useCallback(
    (id: number) => {
      void desktop.invoke('browser:back', { id }).then(remember).catch(failed(id, 'go back in'))
    },
    [remember, failed]
  )
  const forward = useCallback(
    (id: number) => {
      void desktop
        .invoke('browser:forward', { id })
        .then(remember)
        .catch(failed(id, 'go forward in'))
    },
    [remember, failed]
  )
  const reload = useCallback(
    (id: number, hard: boolean) => {
      void desktop.invoke('browser:reload', { id, hard }).then(remember).catch(failed(id, 'reload'))
    },
    [remember, failed]
  )
  const stop = useCallback((id: number) => desktop.send('browser:stop', { id }), [])
  const devtools = useCallback(
    (id: number) => {
      void desktop
        .invoke('browser:devtools', { id })
        .then(remember)
        .catch(failed(id, 'open DevTools for'))
    },
    [remember, failed]
  )
  const find = useCallback(
    (id: number, query: string, forward: boolean) => {
      void desktop.invoke('browser:find', { id, query, forward }).catch(failed(id, 'search'))
    },
    [failed]
  )
  const stopFind = useCallback(
    (id: number) => {
      void desktop.invoke('browser:stopFind', { id }).catch(failed(id, 'stop searching'))
    },
    [failed]
  )
  const zoom = useCallback(
    (id: number, level: number) => {
      void desktop.invoke('browser:zoom', { id, level }).then(remember).catch(failed(id, 'zoom'))
    },
    [remember, failed]
  )
  const width = useCallback(
    (id: number, wanted: BrowserWidth) => {
      void desktop.invoke('browser:width', { id, width: wanted }).then(remember).catch(failed(id, 'change its width'))
    },
    [remember, failed]
  )
  const clearStorage = useCallback(
    (id: number) => {
      void desktop
        .invoke('browser:clearStorage', { id })
        .then(remember)
        .catch(failed(id, 'clear the browsing data of'))
    },
    [remember, failed]
  )
  const shareTargets = useCallback(() => desktop.invoke('browser:shareTargets'), [])
  const suggest = useCallback((text: string) => desktop.invoke('browser:suggest', { text }), [])
  const forget = useCallback((url: string) => desktop.send('browser:forget', { url }), [])
  const clearHistory = useCallback(() => desktop.send('browser:clearHistory'), [])
  const share = useCallback(
    (id: number, session: number | null) => {
      void desktop.invoke('browser:share', { id, session }).then(remember).catch(failed(id, 'share'))
    },
    [remember, failed]
  )
  const evaluate = useCallback(
    (id: number, source: string) => desktop.invoke('browser:eval', { id, source }),
    []
  )

  /**
   * The count of menu layer opens, and what the open one does with what the
   * layer reports: a menu's pick by id, the suggestions' pick and hover by
   * index, and a close.
   */
  const layerTurn = useRef(0)
  const layerOpen = useRef<{ turn: number; on: LayerHandlers } | null>(null)
  useEffect(
    () =>
      desktop.on('browser:layer-event', (event) => {
        const open = layerOpen.current
        if (open === null || open.turn !== event.turn) return
        if ('pick' in event) open.on.pick?.(event.pick)
        else if ('row' in event) open.on.row?.(event.row)
        else if ('hover' in event) open.on.hover?.(event.hover)
        else {
          layerOpen.current = null
          open.on.closed(event.closed)
        }
      }),
    []
  )
  const menuLayerIn = useCallback((window: string | undefined): MenuLayerPort => {
    /** One open: the content and its rectangle sent now and on each update, until it closes. */
    const begin = <C extends BrowserLayerContent>(content: C, rect: BrowserLayerRect, on: LayerHandlers) => {
      const turn = ++layerTurn.current
      layerOpen.current = { turn, on }
      const send = (next: C, at: BrowserLayerRect): void => {
        // The look on each send: a theme changed while a menu is open repaints it too.
        desktop.send('browser:layer', { open: { turn, rect: at, content: next, look: lookOfDocument(), ...(window === undefined ? {} : { window }) } })
      }
      send(content, rect)
      const current = (): boolean => layerOpen.current?.turn === turn
      return {
        turn,
        update: (next: C, at: BrowserLayerRect): void => {
          if (current()) send(next, at)
        },
        close: (): void => {
          if (!current()) return
          layerOpen.current = null
          desktop.send('browser:layer', { close: { turn } })
        },
        current
      }
    }
    return {
      open: (menu, rect, on) => {
        const { update, close } = begin(menu, rect, { pick: on.pick, closed: on.closed })
        return { update, close }
      },
      openSuggestions: (content, rect, on) => {
        const { turn, update, close, current } = begin(content, rect, {
          row: on.pick,
          hover: on.hover,
          closed: () => on.closed('blur')
        })
        return {
          update,
          close,
          blurred: () => {
            if (current()) desktop.send('browser:layer', { blurred: { turn } })
          }
        }
      },
      openKeys: (content, rect) => begin(content, rect, { closed: () => undefined })
    }
  }, [])
  const menuLayer = useMemo(() => menuLayerIn(undefined), [menuLayerIn])
  const setDividerHeld = useCallback((held: boolean) => desktop.send('browser:dividerHeld', { held }), [])

  return {
    views,
    openings,
    reopen,
    stills,
    entries,
    icons,
    open,
    close,
    navigate,
    back,
    forward,
    reload,
    stop,
    devtools,
    find,
    stopFind,
    zoom,
    width,
    clearStorage,
    shareTargets,
    share,
    evaluate,
    sendBounds: covers.place,
    setShowing: covers.show,
    setSuppressed: covers.suppress,
    setDividerHeld,
    suggest,
    forget,
    clearHistory,
    menuLayer,
    menuLayerIn,
    error,
    dismissError: () => setError(null),
    availability
  }
}
