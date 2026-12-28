import {
  app,
  net,
  session,
  shell,
  WebContentsView,
  type BrowserWindow,
  type Input,
  type MouseInputEvent,
  type NavigationEntry,
  type Session,
  type WebContents,
  type WebPreferences,
  type WindowOpenHandlerResponse
} from 'electron'
import {
  agentReach,
  BROWSER_PROJECT_URLS_MAX,
  browserReachAllows,
  isLoopbackUrl,
  resolveBrowserAddress,
  suggestBrowserAddresses,
  type AppSettings,
  type BrowserHistory,
  type BrowserReach,
  type BrowserSuggestions
} from '@floti/core'
import { flushCookies, keepSignIns, writeCookies, type CookieKeeper } from './browserCookies'
import { TITLEBAR_HEIGHT } from './chrome'
import { createFavicons } from './favicons'
import { browserKeyCommand, COMMANDS_FOR_THE_WINDOW, COMMANDS_THAT_REPEAT } from '../shared/browserKeys'
import {
  BROWSER_TABS_MAX,
  type BrowserAvailability,
  type BrowserCommandEvent,
  type BrowserConsoleEntry,
  type BrowserFavicon,
  type BrowserOpened,
  type BrowserShare,
  type BrowserState,
  type BrowserWidth
} from '../shared/ipc'

/**
 * The browser pane's main-process half: a dev-server viewport, not a browser.
 *
 * Five things live here and none of them can live anywhere else.
 *
 * **The view itself has to be a `WebContentsView`.** The renderer's CSP allows
 * `frame-src floti-content:` and nothing else (`renderer/index.html`), so an
 * `<iframe src="http://localhost:3000">` is blocked before it starts, and the
 * artifact path it *does* allow is deliberately network-less (`ARTIFACT_CSP` in
 * `content.ts`). A `WebContentsView` has web contents of its own and is
 * unaffected by either.
 *
 * **So the view is main-owned state, like a pty.** React paints a placeholder
 * rectangle and sends its bounds; everything about lifetime is here. That is
 * not tidiness: the window unmounts a panel each time another session is shown, and a
 * view destroyed on unmount is a page whose scroll position, form state and
 * session cookie are gone every time somebody looks at something else.
 *
 * **One partition, shared by every view, and never the renderer's.**
 * `persist:floti-browser` puts cookies and localStorage under the app's own data
 * directory - which moves with `PORTABLE_EXECUTABLE_DIR`, so a check's browser
 * profile lands in the check's directory and a portable install keeps its
 * profile on the stick. Main keeps its session cookies across a restart and
 * reads nothing else out of it (`browserSession()`). It is configured exactly
 * once, in `browserSession()`, because a posture applied per view is a posture
 * a future view can be created without.
 *
 * **The app-global navigation deny is not loosened.** `index.ts` denies
 * `will-navigate` and every `window.open` on every web-contents Electron
 * creates. These views are exempted through a registry of `webContents.id`
 * consulted *inside* that guard - `browserWillNavigate` and
 * `browserWindowOpen` below - so the app's own renderers keep the lock and the
 * exemption is a lookup rather than a hole. The registry is filled the moment a
 * view is constructed and emptied the moment it is destroyed.
 *
 * **Hiding is `setVisible(false)`, and that was measured.** A native view
 * paints above all renderer DOM, so it has to get out of the way whenever a
 * dialog is up; and an agent will drive a page the user is not looking at
 * (M17), so whatever hides it must leave it capturable, scriptable and
 * clickable. The spike run for this milestone put a `WebContentsView` through
 * all three states on Electron 43.3.0 - shown, `setVisible(false)`, and parked
 * outside the window - repainting the page a colour it had never been *after*
 * each hide so that a stale frame could not pass for a live capture. All three
 * came back with the fresh colour, the right `executeJavaScript` answer, and a
 * synthesised click counted in the page. `setVisible(false)` is therefore the
 * mechanism, because it is the one that also stops the view painting;
 * `BROWSER_LIVE_WHILE_HIDDEN` below is that answer pinned where the code is.
 *
 * **And a sixth thing, which M17 added.** A page a session opened is never
 * mounted by the window, so it never reports a rectangle and its document would
 * never paint - and every one of the three guarantees above turns out to have
 * required a document that has painted once. `AGENT_PEEK` is the answer and the
 * comment there is the measurement; `openFor`, `showAgentView` and
 * `primeAgentView` are the three lines of it.
 */

/**
 * The spike's answer, recorded.
 *
 * Measured 2026-08-16 on Electron 43.3.0: with `setVisible(false)`,
 * `capturePage` returns a **freshly painted** frame, `executeJavaScript`
 * resolves, and `sendInputEvent` reaches the document.
 *
 * Freshness was the part worth measuring properly, because a compositor that
 * suspended after a moment would make an early probe pass and M17 fail. So the
 * spike hid the view and then repainted the page a colour it had never been at
 * half a second, two, five, ten and twenty seconds - and captured the new
 * colour every time, with none of the old one. Parking the view outside the
 * window behaves identically, so the two are interchangeable on this point and
 * `setVisible(false)` wins on the other one: it is the only one of the two that
 * actually stops the view painting.
 *
 * If a future Electron changes that, the choice below changes with it.
 */
export const BROWSER_LIVE_WHILE_HIDDEN = true

/** The partition every browser view shares. Never the window's session. */
export const BROWSER_PARTITION = 'persist:floti-browser'

/**
 * Which session opened a page, and the identity a tool is checked against.
 *
 * `key` is the session's bearer token and is never shown anywhere: it is what
 * makes "only a page this session opened" a comparison rather than a promise,
 * and it cannot be guessed or spoofed from inside a page. `name` is the page's
 * label - the thing a person reads in the panel's header and the whole of the
 * attribution affordance.
 */
export interface BrowserOpener {
  key: string
  name: string
  /** Its number on this PC's host, for the window. */
  session: number
}

/** A share: the session's identity for the tools, and its id for the window. */
export interface BrowserShareTo {
  opener: BrowserOpener
  session: number
}

/**
 * The rectangle a view gets when **nothing is looking at it**.
 *
 * A page the window has mounted reports its own rectangle every frame. A page an
 * agent opened has no pane at all - the window only mounts the panel
 * for the page in front - so without this it would sit at the 0x0 every view is
 * constructed with, and every claim M17 makes about a page nobody is looking at
 * would be a claim about a view with no pixels: a screenshot of nothing, a
 * click at a coordinate outside the page, a layout that never ran.
 *
 * So an agent-opened view is given a page-sized rectangle up front, hidden. It
 * is replaced the moment the user brings that page to the front and the pane
 * starts reporting - this is the *floor*, not a second layout.
 */
const AGENT_VIEW_SIZE = { width: 1280, height: 800 }

/**
 * The rectangle an agent's first page is loaded into, and the ceiling on how
 * long it stays there.
 *
 * **M16's guarantee has a precondition nobody had reason to notice: the
 * document has to have painted once while the view was shown.**
 * `setVisible(false)` leaves a view capturable, scriptable and clickable - that
 * is the spike - but every measurement behind it was made on a page that had
 * been on screen first, and the spike's freshness probe repainted a document
 * that was *already* composited. A view whose document has never
 * painted is a different thing, and it was measured while writing M17, on
 * Electron 43.3.0:
 *
 *   - `executeJavaScript` answers perfectly, so nothing looks broken;
 *   - `window.innerWidth` and `innerHeight` are **0**, whatever `setBounds` was
 *     told, so `body` is 0x0 and every element reads as invisible to a
 *     snapshot;
 *   - `capturePage()` comes back empty;
 *   - and a synthesised click lands on nothing, because hit-testing needs the
 *     compositor data a frame would have produced.
 *
 * Which is four of the five things M17 exists to do. Three ways round it were
 * tried and measured before this one:
 *
 *   - **parking the view outside the window** leaves it occluded, so the
 *     viewport stays 0x0 - `setVisible` is not the deciding factor;
 *   - **`webContents.enableDeviceEmulation`**, which forces a viewport size for
 *     DevTools, **crashes the process** on a `WebContentsView`: the run died
 *     with no report at all;
 *   - **showing it empty before the load** gives the page a viewport and a
 *     snapshot, and still leaves capture and click dead - which is what says
 *     the precondition is about the *document* painting rather than about the
 *     view having been shown.
 *
 * So the document is loaded into a view that is genuinely on screen, at the
 * **full size a page expects**, positioned so that all but a two-pixel corner
 * of it falls outside the window and is clipped away. Chromium sees a shown,
 * unoccluded, 1280-wide widget and gives the page a real viewport and a real
 * frame; the user sees two pixels in the bottom corner for as long as the page
 * takes to load. Then it is hidden, and only *moved* - never resized, because a
 * `setBounds` on a hidden view does not reach the renderer either, so a view
 * loaded small and enlarged afterwards keeps the small viewport for ever. That
 * was measured too.
 *
 * `BR-33` is what says all of it still holds, and it reads the screen rather
 * than this file: the window is photographed while every tool runs against the
 * page, and the page's colour must appear nowhere in it.
 */
const AGENT_PEEK = 2
/** A page that never finishes loading is still a page. Past this it is hidden
 * anyway, with whatever it has painted. */
const AGENT_PRIME_MAX_MS = 15_000

/**
 * How many popup windows a browser view may have open at once.
 *
 * Small on purpose. A sign-in needs one, and a provider that hands off to
 * another provider needs two; past that the number stops describing an auth
 * flow and starts describing a page opening windows at somebody. The pane is
 * where the refusal is said, so a flow that genuinely needed a fifth window
 * fails with a sentence rather than silently.
 */
export const BROWSER_POPUPS_MAX = 4

/** The size a popup gets when the page named none. A sign-in dialog's shape. */
const POPUP_DEFAULT = { width: 520, height: 640 }
/** And the range one is clamped into, so `window.open` cannot size a window
 * off the screen or down to a slit. */
const POPUP_MIN = { width: 320, height: 320 }
const POPUP_MAX = { width: 1400, height: 1100 }

/** How long a refused connection is retried before the pane gives up. */
const RETRY_FOR_MS = 30_000
/** The backoff between retries, in milliseconds, then every 4s. */
const RETRY_STEPS_MS = [300, 600, 1200, 2400, 4000]

/** Lines kept per view. Past this the oldest goes. */
const CONSOLE_RING = 1000

/**
 * Chromium's code for a connection that was refused outright.
 *
 * The only failure worth retrying: it is what a dev server that has not started
 * yet looks like, and it is distinguishable from a name that does not resolve,
 * a certificate that was rejected and a server that answered.
 */
const ERR_CONNECTION_REFUSED = -102
/** And the one for a load a *newer* navigation superseded, which is not a failure. */
const ERR_ABORTED = -3

interface View {
  id: number
  width: BrowserWidth
  view: WebContentsView
  /**
   * The `webContents.id` this view was constructed with, kept rather than read.
   *
   * It is the key into the navigation-guard registry, and the moment it is
   * needed most - retiring a view - is the moment it can no longer be asked
   * for: a page that closed itself leaves `view.webContents` undefined, so a
   * `destroy` that read the id off the object would throw on its way to
   * removing the exemption and leave the id in the registry for ever.
   */
  webContentsId: number
  project: string | null
  /** The addresses it reached by sending a form. Such a page is never restored, as that could send the form again. */
  sent: Set<string>
  console: BrowserConsoleEntry[]
  /** What the pane should say is wrong, or null. */
  problem: string | null
  /**
   * The address this page was last asked for and refused, or null. It is what
   * the address bar shows and the page is named after while the view has loaded
   * nothing, so a page opened at an address the reach rule turned away says
   * which one; once a page has loaded, the page's own address is the truth.
   */
  refused: string | null
  /**
   * The address this page was asked to load - from the bar, or by an agent's
   * open or navigate - from the moment it was asked until the navigation
   * commits, fails, is stopped or is superseded; null otherwise. What the bar
   * shows meanwhile, because `getURL()` is the last *committed* address: `''`
   * on a new page and the old page's on an open one until the response arrives
   * (measured on Electron 43.3.0).
   *
   * Only `load` sets it. A navigation a page started itself - a link, a form,
   * a script setting `location` - never does, and one that starts while this
   * is set clears it: the bar does not show an address a page chose before the
   * page is actually there, which is Chrome's rule against spoofing.
   */
  pending: string | null
  /** The address a retry is trying to reach, and when it gives up. */
  retry: { url: string; until: number; step: number; timer: NodeJS.Timeout | null } | null
  find: { query: string; matches: number; active: number } | null
  /** The id `findInPage` returned for the newest search. Results for any other are stale. */
  findRequest: number | null
  /** The session that opened this page, or null when the user did. */
  openedBy: BrowserOpener | null
  /** Set once the session in `openedBy` has ended (`revoke`). Its name stays; its reach does not. */
  openerEnded: boolean
  /**
   * Whether this page, the user's, is held to an agent's reach as well: an
   * agent opened it as a panel (`desktop_arrange`). Until the user sends it
   * somewhere by hand.
   */
  heldToAgents: boolean
  /** Whether the address in `pending` was the user's to give, from the bar: the pane's reach alone decides on it and its redirects. */
  byHand: boolean
  /**
   * The session the user let read and drive this page, and that session's id
   * for the window. Only ever on a page the user opened, and gone the moment
   * that session ends.
   */
  sharedWith: BrowserShareTo | null
  /** Whether this view is attached to the window's content view right now. */
  attached: boolean
  /**
   * Whether this view is sitting outside the window because nothing has ever
   * reported a rectangle for it. True only for a page an agent opened that the
   * user has not brought to the front; `bounds()` clears it for good.
   */
  parked: boolean
  /**
   * How many of an agent's input events are being delivered right now.
   * `sendInputEvent` raises `before-input-event` and `before-mouse-event`
   * synchronously (both measured on Electron 43.3.0), so a key an agent
   * presses or a click it makes arrives while this is above zero. A key is
   * then the page's, never a browser command: an agent pressing Ctrl+T
   * must not open the user a page, nor Ctrl+W close one. A click is no press
   * of the user's: it leaves the address suggestions open.
   */
  agentInput: number
  /**
   * How many wheel events an agent's scrolls still have to raise. Electron
   * hands Chromium each wheel sent with `sendInputEvent` as two, its begin and
   * its end, and the second is raised after the call returns (measured on
   * 43.8.10), with nothing on it that tells it from a person's.
   */
  agentWheels: number
  /**
   * Set while the page has the whole screen (`requestFullscreen`): what sizes
   * the view to the window, kept so it can be unhooked from the window's
   * `resize` when the page lets go.
   */
  fullscreen: { window: BrowserWindow; fill: () => void } | null
  /** The panel window the view is in, by its name, or null for Floti's window. */
  window: string | null
  /** Where the pane last put this view, and whether it showed. Fullscreen puts it back here. */
  placed: { x: number; y: number; width: number; height: number; radius: number; visible: boolean } | null
  /** The page's icon as the window last heard it (`browser:favicon`), or null. */
  icon: string | null
  /** The origin of the page `icon` came from. A navigation to another origin clears the icon. */
  iconOrigin: string | null
  /**
   * Counts the icon reports and the navigations that clear one, so an icon
   * fetched for a page that has since gone elsewhere, or reported again, is
   * dropped when it lands.
   */
  iconTurn: number
}

export interface BrowserHost {
  /** Whether the pane runs here (`browser-sandbox.ts`). While it does not, nothing opens a view. */
  readonly availability: BrowserAvailability
  open(request: { url?: string; project?: string | null; forAgent?: boolean; was?: number }): {
    state: BrowserState | null
    problem: string | null
  }
  navigate(id: number, input: string): BrowserState | null
  back(id: number): BrowserState | null
  forward(id: number): BrowserState | null
  reload(id: number, hard: boolean): BrowserState | null
  /** Stop the load in progress, and any retry: the bar goes back to the committed address. */
  stop(id: number): BrowserState | null
  /** Gives a page the keyboard. */
  focus(id: number): void
  close(id: number): void
  states(id?: number): BrowserState[]
  evaluate(id: number, source: string): Promise<{ ok: boolean; value: string; error: string | null }>
  devtools(id: number): BrowserState | null
  find(id: number, query: string, forward: boolean): void
  stopFind(id: number): void
  zoom(id: number, level: number): BrowserState | null
  /** How wide its panel shows it. The panel gives the page its bounds. */
  width(id: number, width: BrowserWidth): BrowserState | null
  clearStorage(id: number): Promise<BrowserState | null>
  /** The address bar's suggestions for what is typed, ranked over the history in memory. */
  suggest(text: string): BrowserSuggestions
  /** Forget one page from the history (Shift+Delete on a suggestion). */
  forget(url: string): void
  /** Forget the whole history (the More menu's Clear browsing history). */
  clearHistory(): void
  /** The page as a picture (a PNG data URL), for the window to show while the view stands down. */
  snapshot(id: number): Promise<string | null>
  entries(id: number): BrowserConsoleEntry[]
  bounds(payload: {
    id: number
    x: number
    y: number
    width: number
    height: number
    /** In CSS pixels, as the rest: how round the page's corners are. */
    radius: number
    visible: boolean
    /** The panel window it is in, by its name: the view moves there, and is not loaded again. */
    window?: string
  }): void
  /** A panel window is going: the pages in it go back to Floti's window, hidden until it says where. */
  leaveWindow(name: string): void
  /** Destroys every view. Called from `before-quit`, beside `sessions.shutdown()`. */
  shutdown(): void

  // -------------------------------------------------------------------------
  // The agent surface (M17)
  //
  // Separate entry points rather than an extra argument on the ones above, and
  // that is the point: every call that carries a `BrowserOpener` is a call a
  // session made, and the two things that make an agent different from the
  // pane - attribution, and the narrower reach - are visible at the call site
  // rather than folded into a boolean somewhere inside.
  // -------------------------------------------------------------------------

  /**
   * Open a page **for a session**, at a URL that has already been through the
   * reach rule. The page carries the session's name and is hidden, with a
   * rectangle, because nothing is looking at it.
   */
  openFor(
    opener: BrowserOpener,
    url: string
  ): Promise<{ state: BrowserState | null; problem: string | null }>
  /**
   * Navigate a page the session opened or the user shared with it. Refuses
   * anything else, in a sentence.
   */
  navigateFor(
    opener: BrowserOpener,
    id: number,
    url: string
  ): { state: BrowserState | null; problem: string | null }
  /** Close a page the session opened. Refuses anything else, in a sentence. */
  closeFor(opener: BrowserOpener, id: number): { closed: boolean; problem: string | null }
  /** Who opened a view, or null. The comparison behind `closeFor`. */
  openerOf(id: number): BrowserOpener | null
  /** The session the user shared a view with, or null. */
  sharedWith(id: number): BrowserOpener | null
  /**
   * Let a session read and drive a page the user opened, or (`null`) take it
   * back. One share at a time; a new one replaces the old. Answered unchanged
   * for a page an agent opened, which is its session's already, and for a
   * session `sessionOpener` does not answer for.
   */
  share(id: number, session: number | null): BrowserState | null
  /** The sessions a page can be shared with right now. */
  shareTargets(): BrowserShare[]
  /**
   * A session has ended and its token with it: every page shared with it is
   * taken back, and the pages it opened stop saying it can drive them.
   */
  revoke(key: string): void
  /** A panel divider of Floti's window is held: the mouse over a page there is the divider's until it is let go. */
  dividerHeld(held: boolean): void
  /** The view's rectangle and page-side size, for aiming input at it. */
  viewport(id: number): { width: number; height: number; zoom: number } | null
  /** The view's own frame as PNG bytes. What `browser_screenshot` returns. */
  capturePng(id: number): Promise<{ width: number; height: number; png: Buffer } | null>
  /** A real mouse press and release at a point in the view. */
  pointer(
    id: number,
    x: number,
    y: number,
    options?: { button?: 'left' | 'right' | 'middle'; clickCount?: number }
  ): Promise<void>
  /** A real pointer move to a point in the view, and nothing pressed: a hover. */
  hover(id: number, x: number, y: number): Promise<void>
  /**
   * A real wheel turn at a point in the view, by `dx` and `dy` pixels -
   * positive is right and down. Whatever is under the point scrolls, as it
   * would under a person's wheel.
   */
  scroll(id: number, x: number, y: number, dx: number, dy: number): Promise<void>
  /** Real key events for each character. Goes wherever the page's focus is. */
  typeInto(id: number, text: string): Promise<void>
  /** One key, with modifiers. `Enter`, `Tab`, `ArrowDown`, `a`. */
  press(
    id: number,
    key: string,
    modifiers?: readonly ('shift' | 'control' | 'alt' | 'meta')[]
  ): Promise<void>
}

export interface BrowserHostOptions {
  window: () => BrowserWindow | null
  /** A panel window by its name (`panelWindows.ts`), or null when it is gone. */
  panelWindow?: (name: string) => BrowserWindow | null
  /** Read through a function: the reach posture can change while a view is open. */
  settings: () => AppSettings
  /** Writes the remembered per-project addresses. Main owns them, like the view. */
  writeSettings: (patch: Partial<AppSettings>) => void
  /**
   * Where the pages the user visits are recorded, for the address bar's
   * suggestions. Main owns it, like the view: it is the side that knows a
   * navigation committed.
   */
  history: BrowserHistory
  onChanged: (state: BrowserState) => void
  /**
   * A page the window did not ask for: a page's `window.open`, or an agent's.
   * Also a page the window already has, brought to the front: the
   * one a popup window opened from, when that popup closes.
   */
  onOpened: (opened: BrowserOpened) => void
  onClosed: (id: number) => void
  /** A browser key pressed with the caret in a page - see `before-input-event` in `create`. */
  onCommand: (command: BrowserCommandEvent) => void
  /**
   * The OS whose browser keys a page's key presses are read against
   * (`browserKeyCommand`): Cmd chords on `darwin`, Ctrl chords elsewhere.
   * `process.platform` unless a test names one.
   */
  platform?: NodeJS.Platform
  /**
   * Whether the pane may run: off when the desktop runs without Chromium's sandbox
   * (`browser-sandbox.ts`). Available unless a caller says otherwise.
   */
  availability?: BrowserAvailability
  /**
   * A session's identity at the tool endpoint, by the id the window names it
   * by - or null for one that cannot take a share: ended, started without the
   * tools, or the tools switched off. The token comes in here and goes no
   * further than the page it is shared on.
   */
  sessionOpener: (session: number) => BrowserOpener | null
  /** Every session `sessionOpener` answers for. */
  shareTargets: () => BrowserShare[]
  onLogged: (id: number, entry: BrowserConsoleEntry) => void
  /** A page's icon changed. Only on a change, never with every announce. */
  onFavicon: (favicon: BrowserFavicon) => void
  /**
   * A view was added to a window or raised to its top: Floti's, or a panel
   * window by its name. That window's menu layer (`menuLayer.ts`) is added
   * again after it, so the bar's menus draw above every page.
   */
  onViewRaised?: (window: string | null) => void
  /**
   * A person's mouse press reached a page, whoever's page it is; never an
   * agent's click. The menu layer closes the address suggestions on it
   * (`menuLayer.ts`).
   */
  onPagePress?: (id: number) => void
  /** A person's input of type `type` reached a page; never an agent's (`lastUse.ts`). */
  onPageInput?: (type: string) => void
  /** A key a person pressed in a page, before the page and the browser's own keys. True when it was taken. */
  onPageKey?: (contents: WebContents, event: { preventDefault: () => void }, input: Input) => boolean
}

// ---------------------------------------------------------------------------
// The exemption registry
// ---------------------------------------------------------------------------

/**
 * The `webContents.id` of every live browser view.
 *
 * Module-level rather than on the host because the guard that reads it is
 * `app.on('web-contents-created')` in `index.ts`, which is armed before any
 * host exists and covers web contents this file did not make. A view is added
 * the instant it is constructed and removed the instant it is destroyed, so an
 * id that has been recycled onto some other web contents cannot inherit the
 * exemption.
 */
const exempt = new Set<number>()

/** For the tests: proof the exemption is a finite set and not a mood. */
export function exemptedWebContents(): number[] {
  return [...exempt]
}

/**
 * The app-global `will-navigate` guard's one question.
 *
 * Returns true only for a browser view going somewhere `browserReachAllows`
 * allows. Everything else - the app's own renderer, the spike page, an
 * artifact frame - gets false and is prevented, which is the posture the app
 * had before this pane existed and still has.
 *
 * A refusal is recorded on the view so the pane can paint a sentence rather
 * than sit there having silently done nothing.
 */
export function browserWillNavigate(webContentsId: number, url: string): boolean {
  if (!exempt.has(webContentsId)) return false
  const host = hostForContents(webContentsId)
  if (host === null) return false
  return host.allowNavigation(webContentsId, url)
}

/**
 * The app-global `will-redirect` guard's one question: whether a server's
 * redirect may be followed, which `will-navigate` never hears of (measured on
 * Electron 43.8.10). It is about browser views and their popups alone: nothing
 * else here loads an address that a server could redirect.
 */
export function browserWillRedirect(webContentsId: number, url: string): boolean {
  if (!exempt.has(webContentsId)) return true
  return hostForContents(webContentsId)?.allowRedirect(webContentsId, url) ?? false
}

/**
 * The app-global window-open guard's one question.
 *
 * **Deny is still the answer for everything that is not a browser view**, and
 * that half has not moved: the window, the spike page, an artifact frame and
 * every future web-contents Electron makes are refused here without consulting
 * anything.
 *
 * What a browser view gets is one of two answers, chosen by what the page
 * actually asked for:
 *
 *   - a **page in the browser**, for `target="_blank"`, a plain
 *     `window.open` and a middle click. The page adopts the web contents
 *     Chromium made for it, so `window.open` returns a live handle and the new
 *     page keeps `window.opener` - see `adoptPage`;
 *   - a **window**, for a `window.open` that asked for one - disposition
 *     `new-window` with features, a size or `popup` - because a sign-in dialog
 *     is a window in every browser.
 *
 * Both keep the opener, and that is the point of both. A popup OAuth flow is
 * two things: `window.open` must return a live handle, and the opened page
 * must reach the opener through `window.opener.postMessage` to hand back the
 * code. A page loaded fresh into a new page had neither - the library reported
 * a blocked popup or never heard back, and the next attempt opened another
 * page. Nothing else about the posture moves: the popup and the page are on
 * the same partition with the same permissions, refused downloads and
 * loopback-only certificate rule, they are exempted through the same registry
 * by id, and every navigation they make goes through `browserReachAllows`
 * exactly as the pane's do.
 */
export function browserWindowOpen(
  webContentsId: number,
  details: { url: string; disposition: string; features: string }
): WindowOpenHandlerResponse {
  if (!exempt.has(webContentsId)) return { action: 'deny' }
  return hostForContents(webContentsId)?.windowOpen(webContentsId, details) ?? { action: 'deny' }
}

/**
 * The one host, found from a web contents id.
 *
 * There is exactly one window and therefore one host, but this is written as a
 * lookup rather than a global because the alternative - a module-level `let
 * host` - is a variable a second window would silently overwrite.
 */
const hosts = new Set<InternalHost>()
function hostForContents(id: number): InternalHost | null {
  for (const host of hosts) if (host.owns(id)) return host
  return null
}

interface InternalHost {
  owns(webContentsId: number): boolean
  allowNavigation(webContentsId: number, url: string): boolean
  allowRedirect(webContentsId: number, url: string): boolean
  windowOpen(
    webContentsId: number,
    details: { url: string; disposition: string; features: string }
  ): WindowOpenHandlerResponse
  /** A download this partition refused, so every open pane can say so. */
  noteDownload(url: string): void
  /** Whether these are a page's view: a view's contents, not a popup's. */
  isPage(webContentsId: number): boolean
  /** A page sent a form to an address. */
  noteSent(webContentsId: number, url: string): void
}

// ---------------------------------------------------------------------------
// The shared partition
// ---------------------------------------------------------------------------

let configured: Session | null = null
/** What keeps the partition's session cookies, installed with it. */
let keeper: CookieKeeper | null = null

/**
 * The browser profile, configured once.
 *
 * Everything a page might ask this process for is answered here, and every
 * answer is stated rather than left to a default - Electron's defaults do not
 * all deny, and a posture that depends on which ones do is a posture that
 * changes with the runtime.
 *
 * **Cookies are handled in main and nowhere else.** `keepSignIns`
 * (`browserCookies.ts`) keeps session cookies across a restart by setting each
 * again with an expiry 30 days out, and gives the partition a user agent
 * without Electron's and the app's tokens. No cookie's name or value is
 * logged or sent to the renderer, the host or an agent tool, and nothing reads
 * localStorage or any other credential. The only other call on what the
 * partition stores is `clearStorageData`, from a button in the pane.
 */
export function browserSession(): Session {
  if (configured !== null) return configured
  const partition = session.fromPartition(BROWSER_PARTITION)
  keeper = keepSignIns(partition, app.getName())

  /*
   * Two permissions, for the page somebody is in, and nothing else.
   *
   * Writing to the clipboard, for the Copy buttons every docs site and
   * dashboard has, and the whole screen, for a video or a slide deck. Both go
   * only to a page in the browser that has the keyboard: Chromium already
   * wants a click for either, and the focus test is what keeps them from a
   * page an agent is clicking in the background, and from popups, which are
   * sign-in windows and need neither. Measured on Electron 43.3.0: a Copy
   * button asks for `clipboard-sanitized-write`, `requestFullscreen` for
   * `fullscreen`.
   *
   * Reading the clipboard stays denied. Chrome asks before a page may read it,
   * the desktop has nowhere to ask, and a clipboard holds passwords; Ctrl+V still
   * pastes, because a paste the user made needs no permission. Everything
   * else - camera, microphone, location, notifications - stays denied, and the
   * two are named rather than filtered, because a list of permissions to allow
   * is a list somebody extends.
   */
  partition.setPermissionRequestHandler((contents, permission, callback) => {
    callback(pageMay(contents, permission))
  })
  partition.setPermissionCheckHandler(
    (contents, permission) => contents !== null && BROWSER_PERMISSIONS.has(permission) && isPage(contents.id)
  )
  partition.setDevicePermissionHandler(() => false)

  /*
   * Downloads, denied, with the handoff.
   *
   * The desktop's browser does not put files on your disk - the app has no download
   * manager, no place to put one, and no business being the thing that wrote an
   * executable into somebody's Downloads folder. The URL goes to the system
   * browser instead, which does have all three.
   *
   * `shell.openExternal` on an arbitrary scheme is a way to run a program, so
   * the same http/https rule the pane navigates under applies here.
   */
  partition.on('will-download', (event, item) => {
    event.preventDefault()
    const url = item.getURL()
    if (browserReachAllows(url, 'web').allowed) void shell.openExternal(url)
    for (const host of hosts) host.noteDownload(url)
  })

  /**
   * A self-signed certificate is accepted for **loopback only**.
   *
   * A local dev server on https with a certificate it minted itself is the
   * exact case this pane exists for, and refusing it would make the pane
   * useless for the framework that turned https on by default. Everywhere else
   * `-3` hands the verdict back to Chromium, which refuses - and there is
   * deliberately **no `certificate-error` handler anywhere in the desktop**, so there
   * is no click-through: a bad certificate on a real host is a page that does
   * not load and a sentence in the pane.
   */
  partition.setCertificateVerifyProc((request, callback) => {
    callback(isLoopbackHostname(request.hostname) ? 0 : -3)
  })

  // Only looked at, and only the page's own request: which addresses a form was sent to (`View.sent`).
  partition.webRequest.onSendHeaders({ urls: ['<all_urls>'], types: ['mainFrame'] }, ({ method, webContentsId, url }) => {
    if (method === 'GET' || webContentsId === undefined) return
    for (const host of hosts) host.noteSent(webContentsId, url)
  })

  configured = partition
  return partition
}

/**
 * Writes the browser partition's cookies to disk, for a quit, once the
 * session cookies being kept have landed: a sign-in finished just before the
 * quit is in the store before it is written. Nothing to do when the partition
 * was never opened.
 */
export function flushBrowserCookies(): Promise<void> {
  if (configured === null || keeper === null) return Promise.resolve()
  return flushCookies(configured.cookies, keeper.settled())
}

/** What a page in the browser may be granted. See `browserSession`. */
const BROWSER_PERMISSIONS: ReadonlySet<string> = new Set(['clipboard-sanitized-write', 'fullscreen'])

/** Whether these web contents are a page in some host's browser. */
function isPage(webContentsId: number): boolean {
  for (const host of hosts) if (host.isPage(webContentsId)) return true
  return false
}

/** One of the two permissions, asked for by a page in the browser that has the keyboard. */
function pageMay(contents: WebContents, permission: string): boolean {
  return (
    BROWSER_PERMISSIONS.has(permission) &&
    !contents.isDestroyed() &&
    isPage(contents.id) &&
    contents.isFocused()
  )
}

/**
 * The web preferences of every page the desktop hosts: a view, a page a view opened,
 * and a popup window.
 *
 * Every one is stated, and the ones that are Electron's default are stated
 * *because* they are: this is the one place in the desktop that renders somebody
 * else's HTML with a network behind it, and a posture made of defaults is a
 * posture that moves when Electron does. One list, so a page opened from
 * another page cannot end up with a second posture.
 */
function viewPreferences(): WebPreferences {
  return {
    // The partition is the one thing that must match exactly: a popup on a
    // different partition could not see the sign-in it was opened to complete.
    session: browserSession(),
    // No preload. Nothing of the desktop's runs in a page, so there is no bridge to
    // abuse and nothing for a hostile page to find.
    contextIsolation: true,
    nodeIntegration: false,
    nodeIntegrationInSubFrames: false,
    sandbox: true,
    webviewTag: false,
    webSecurity: true,
    allowRunningInsecureContent: false,
    experimentalFeatures: false,
    spellcheck: false
  }
}

/**
 * The host part of a URL, or the empty string.
 *
 * A view can legitimately be at `about:blank` - that is what a new page is - and
 * at a URL Chromium is still resolving, so this has to answer rather than throw.
 */
/** What a refused input is remembered as: the address as typed, or nothing for an empty one. */
function refusedAddress(input: string): string | null {
  const typed = input.trim()
  return typed === '' ? null : typed
}

/** The origin of a URL, or null for one that has none (`about:blank`, a typo). */
function originOf(url: string): string | null {
  try {
    const { origin } = new URL(url)
    return origin === 'null' ? null : origin
  } catch {
    return null
  }
}

function hostOf(url: string): string {
  if (url === '') return ''
  try {
    return new URL(url).host
  } catch {
    return ''
  }
}

/**
 * Whether two spellings name the same address. An agent may ask for
 * `http://localhost:3000` and Chromium starts the navigation at
 * `http://localhost:3000/`; both parse to one URL.
 */
function sameAddress(a: string, b: string): boolean {
  if (a === b) return true
  try {
    return new URL(a).href === new URL(b).href
  } catch {
    return false
  }
}

/** `isLoopbackUrl`'s question asked of a bare hostname, which is what a
 * certificate request carries. One list, in core, either way. */
function isLoopbackHostname(hostname: string): boolean {
  return isLoopbackUrl(`https://${hostname.includes(':') ? `[${hostname}]` : hostname}/`)
}

/** A number held inside a range. */
function clamp(value: number, low: number, high: number): number {
  return Math.min(high, Math.max(low, value))
}

/**
 * The width and height out of a `window.open` feature string.
 *
 * Only those two, and only when they parse as positive numbers. Everything else
 * a page can ask for in that string - `location`, `menubar`, `toolbar`,
 * `alwaysRaised` - is either not the desktop's to give or is a thing a page should not
 * be choosing about a window on somebody's screen, so the answer is the one in
 * `windowOpen` rather than whatever the page wrote.
 */
function parseWindowFeatures(features: string): { width?: number; height?: number } {
  const asked: { width?: number; height?: number } = {}
  for (const part of features.split(',')) {
    const [rawName, rawValue] = part.split('=')
    if (rawValue === undefined) continue
    const name = rawName?.trim().toLowerCase()
    const value = Number.parseInt(rawValue.trim(), 10)
    if (!Number.isFinite(value) || value <= 0) continue
    if (name === 'width' || name === 'innerwidth') asked.width = value
    if (name === 'height' || name === 'innerheight') asked.height = value
  }
  return asked
}

/**
 * A view's web contents, or null when there are none.
 *
 * **The one way this file is allowed to reach them**, and the reason is a fault
 * that took the whole pane down. A page may close itself - `window.close()` is
 * the last thing every OAuth popup does - and Chromium destroys those web
 * contents without asking anybody. Electron then leaves
 * `WebContentsView.webContents` **undefined**: not a destroyed object still
 * answering `isDestroyed()`, which is what forty call sites here assumed, but
 * nothing at all. So `entry.view.webContents.isDestroyed()` threw a
 * `TypeError`, and it threw from wherever the next call happened to come in:
 *
 *   - through an invoke - `browser:state`, `navigate`, `open` - it rejected,
 *     and every call site in `useBrowsers.ts` ends in `.catch(() => undefined)`,
 *     so the pane went blank and said nothing;
 *   - through the `browser:bounds` **send**, which has no reply to reject, it
 *     was an uncaught exception in the main process - and Electron answers one
 *     of those with its own error dialog. The pane re-reports its rectangle on
 *     every `ResizeObserver` tick, so the dialog came back as fast as it was
 *     dismissed.
 *
 * A `destroyed` listener now retires the view (see `create`), so an entry in
 * this shape is a race rather than a resting state - but the accessor is what
 * makes the race harmless instead of fatal, and it is cheaper than proving no
 * path can observe the gap.
 */
function contentsOf(entry: View): WebContents | null {
  const wc = entry.view.webContents as WebContents | undefined
  return wc === undefined || wc.isDestroyed() ? null : wc
}

// ---------------------------------------------------------------------------
// The host
// ---------------------------------------------------------------------------

/** What opening a page answers while the pane is off. */
export const BROWSER_OFF_PROBLEM =
  "Floti is running without Chromium's sandbox, so it opens no web page. The browser says how to turn the sandbox on."

/** An address without the part of the page it names. */
const withoutPart = (url: string): string => url.split('#', 1)[0]!

/** How many closed pages' places are remembered: more than the trails on show reach back. */
const CLOSED_MAX = 30

export function createBrowserHost(options: BrowserHostOptions): BrowserHost {
  const views = new Map<number, View>()
  /** Where each page the window closed last was, with its scroll place, for one that is opened at the same address again. */
  const closed = new Map<number, NavigationEntry>()
  let nextId = 1

  const settings = (): AppSettings => options.settings()
  const reach = (): BrowserReach => settings().browserReach
  const platform = options.platform ?? process.platform
  const availability: BrowserAvailability = options.availability ?? { available: true }

  const viewFor = (id: number): View | null => views.get(id) ?? null

  /** Whether an agent's reach is a page's as well: one that a session or an agent opened. */
  const isHeld = (entry: View): boolean => entry.openedBy !== null || entry.heldToAgents

  /** Every rule a page's navigations answer to: the pane's reach, and an agent's on a page that is held to it. */
  const restrictionsFor = (entry: View): BrowserReach[] =>
    isHeld(entry) ? agentReach(reach(), settings().browserMcpLocalOnly) : [reach()]

  /** Whether a page may go to `url` by those rules. A refusal is said on the page. */
  const mayGo = (entry: View, url: string, restrictions: readonly BrowserReach[]): boolean => {
    const decision = browserReachAllows(url, ...restrictions)
    if (decision.allowed) return true
    entry.problem = decision.problem
    log(entry, { level: 'error', message: decision.problem ?? 'refused', source: url, line: 0 })
    announce(entry)
    return false
  }

  /**
   * Icons, fetched through the browser partition with its cookies, as the
   * page's own request for its icon would be. Every redirect stops for the
   * reach check (`favicons.ts`). One cache per window.
   */
  const favicons = createFavicons({
    request: (url) => net.request({ url, session: browserSession(), redirect: 'manual', useSessionCookies: true })
  })

  /** Tell the window a page's icon, when it is a different one. */
  const setIcon = (entry: View, icon: string | null, origin: string | null): void => {
    entry.iconOrigin = icon === null ? null : origin
    if (entry.icon === icon) return
    entry.icon = icon
    options.onFavicon({ id: entry.id, icon })
  }

  /**
   * A view **and** the web contents behind it, or null if either is missing.
   *
   * Every operation that actually touches a page goes through this rather than
   * through `viewFor`, so "there is no page with that id" and "that page's page
   * closed itself" reach the same answer at the same place - see `contentsOf`
   * for what the second one used to do instead.
   */
  const liveFor = (id: number): { entry: View; wc: WebContents } | null => {
    const entry = viewFor(id)
    if (entry === null) return null
    const wc = contentsOf(entry)
    return wc === null ? null : { entry, wc }
  }

  const state = (entry: View): BrowserState => {
    const wc = contentsOf(entry)
    const alive = wc !== null
    const url = alive ? wc.getURL() : ''
    const refusedUrl = url === '' ? entry.refused : null
    const host = hostOf(url !== '' ? url : (refusedUrl ?? ''))
    const errors = entry.console.filter(
      (line) => line.level === 'error' || line.level === 'warning'
    ).length
    return {
      id: entry.id,
      url,
      refusedUrl,
      pendingUrl: entry.pending,
      title: alive && wc.getTitle() !== '' ? wc.getTitle() : host !== '' ? host : (refusedUrl ?? ''),
      host,
      canGoBack: alive && wc.navigationHistory.canGoBack(),
      canGoForward: alive && wc.navigationHistory.canGoForward(),
      loading: alive && wc.isLoading(),
      problem: entry.problem,
      retryingUntil: entry.retry?.until ?? null,
      zoomLevel: alive ? wc.getZoomLevel() : 0,
      width: entry.width,
      errors,
      devtoolsOpen: alive && wc.isDevToolsOpened(),
      find: entry.find,
      project: entry.project,
      // The name, never the key. This crosses to the renderer and is painted
      // in the panel's header; the token it is derived from stays in this process.
      openedBy: entry.openedBy?.name ?? null,
      openerSession: entry.openedBy?.session ?? null,
      openerRunning: entry.openedBy !== null && !entry.openerEnded,
      held: isHeld(entry),
      sharedWith:
        entry.sharedWith === null
          ? null
          : { session: entry.sharedWith.session, name: entry.sharedWith.opener.name }
    }
  }

  const announce = (entry: View): BrowserState => {
    const next = state(entry)
    options.onChanged(next)
    return next
  }

  const log = (entry: View, line: Omit<BrowserConsoleEntry, 'at'>): void => {
    const full: BrowserConsoleEntry = { ...line, at: Date.now() }
    entry.console.push(full)
    if (entry.console.length > CONSOLE_RING) entry.console.shift()
    options.onLogged(entry.id, full)
  }

  /**
   * Remember where a view got to.
   *
   * Written from main rather than from the window because main is the side that
   * knows a navigation *succeeded*: the renderer only ever sees what it asked
   * for, and a redirect, a retry that finally connected, or a `window.open`
   * would all be missing from a list the window kept.
   *
   * The history records only the user's pages. A page an agent opened is the
   * agent's work, not somewhere the user went, and its addresses do not belong
   * in the user's suggestions. A page the user shared with an agent is still
   * the user's.
   */
  const remember = (entry: View, url: string, title: string | null): void => {
    if (entry.openedBy === null) {
      try {
        options.history.visit(url, title)
      } catch {
        // The history is a convenience; a write that fails never fails the
        // navigation the user asked for.
      }
    }
    if (entry.project === null) return
    const current = settings()
    const key = entry.project.toLowerCase()
    const projects = { ...current.browserProjectUrls, [key]: url }
    const keys = Object.keys(projects)
    if (keys.length > BROWSER_PROJECT_URLS_MAX) {
      for (const stale of keys.slice(0, keys.length - BROWSER_PROJECT_URLS_MAX)) {
        delete projects[stale]
      }
    }
    try {
      options.writeSettings({ browserProjectUrls: projects })
    } catch {
      // A remembered address is a convenience. A validator refusing one is a
      // bug worth fixing and never a reason to fail the navigation the user
      // actually asked for.
    }
  }

  const stopRetry = (entry: View): void => {
    if (entry.retry?.timer) clearTimeout(entry.retry.timer)
    entry.retry = null
  }

  /**
   * The quiet reconnect.
   *
   * The papercut this pane's framing exists to remove: you open the viewport,
   * then start `pnpm dev`. Rather than an error page you have to reload, the
   * view keeps knocking for about half a minute and connects when the server
   * appears. Only `ERR_CONNECTION_REFUSED` gets this - a name that does not
   * resolve, a certificate that was refused and a 500 are all answers, and
   * retrying an answer is just asking twice.
   */
  const scheduleRetry = (entry: View, url: string): void => {
    const now = Date.now()
    const until = entry.retry?.until ?? now + RETRY_FOR_MS
    if (now >= until) {
      stopRetry(entry)
      entry.problem = `Nothing is listening at ${url}. Reload once the server is up.`
      announce(entry)
      return
    }
    const step = entry.retry?.step ?? 0
    const wait = RETRY_STEPS_MS[Math.min(step, RETRY_STEPS_MS.length - 1)] ?? 4000
    const timer = setTimeout(() => {
      contentsOf(entry)
        ?.loadURL(url)
        .catch(() => undefined)
    }, wait)
    entry.retry = { url, until, step: step + 1, timer }
    entry.problem = `Waiting for ${url} to answer…`
    announce(entry)
  }

  /**
   * Load a URL that has already been through the reach rule.
   *
   * The rule is applied here *and* in `will-navigate`, and that is not a second
   * copy of it: both call `browserReachAllows`. This one is what turns a
   * refusal into a sentence in the pane before anything is fetched; the
   * `will-navigate` and `will-redirect` ones are what catch a link click, a
   * page navigating itself and a server's redirect, which never come through
   * here at all.
   */
  const load = (entry: View, url: string, byHand = false, before: NavigationEntry | null = null): BrowserState => {
    const decision = browserReachAllows(url, ...(byHand ? [reach()] : restrictionsFor(entry)))
    if (!decision.allowed) {
      stopRetry(entry)
      entry.problem = decision.problem
      entry.refused = url
      log(entry, { level: 'error', message: decision.problem ?? 'refused', source: url, line: 0 })
      return announce(entry)
    }
    const wc = contentsOf(entry)
    if (wc === null) {
      // A page whose page closed itself, asked to go somewhere. Nothing can be
      // loaded into web contents that are gone, and the page is on its way out
      // anyway - what it may not do is fail silently, which is what the
      // swallowed `TypeError` here used to do.
      stopRetry(entry)
      entry.problem = 'This page closed itself.'
      log(entry, { level: 'error', message: entry.problem, source: url, line: 0 })
      return announce(entry)
    }
    stopRetry(entry)
    entry.problem = null
    entry.refused = null
    // Set before the call: Electron starts the navigation inside it, and the
    // `did-start-navigation` that raises is checked against this.
    entry.pending = url
    entry.byHand = byHand
    void (before === null ? wc.loadURL(url) : wc.navigationHistory.restore({ entries: [before] })).catch(() => undefined)
    return announce(entry)
  }

  const windowNamed = (name: string | null): BrowserWindow | null => {
    const win = name === null ? options.window() : (options.panelWindow?.(name) ?? null)
    return win === null || win.isDestroyed() ? null : win
  }
  /** The window a page is in. */
  const windowOf = (entry: View): BrowserWindow | null => windowNamed(entry.window)

  /** Whether a panel divider of Floti's window is held (`dividerHeld`). */
  let holdsDivider = false

  /**
   * A mouse event over a page while a divider is held: kept from the page, and
   * handed to the window, whose divider has captured the pointer. A native view
   * takes the mouse before the window's page can, so without this a drag
   * stopped where the pointer reached the page.
   *
   * Placed by its position on the screen, in the DIPs `sendInputEvent` takes:
   * `x` and `y` are of the frame under the pointer, which is a page's iframe as
   * often as the page. The event names a held button in `button` alone, with no
   * `modifiers` (both measured on Electron 43.8.10), and without the button the
   * divider reads a move as a release.
   *
   * The drag is over for the page at the release, or at the first move without
   * the button, which was let go outside the window.
   */
  const passToDivider = (event: { preventDefault: () => void }, mouse: MouseInputEvent, win: BrowserWindow): void => {
    event.preventDefault()
    const isLeft = mouse.button === 'left'
    if (mouse.type !== 'mouseMove' && !(mouse.type === 'mouseUp' && isLeft)) return
    const isHeld = mouse.type === 'mouseMove' && isLeft
    if (!isHeld) holdsDivider = false
    const { globalX = 0, globalY = 0 } = mouse
    const { x, y } = win.getContentBounds()
    win.webContents.sendInputEvent({
      type: mouse.type,
      x: globalX - x,
      y: globalY - y,
      globalX,
      globalY,
      ...(isLeft && { button: 'left' as const }),
      ...(mouse.type === 'mouseUp' && { clickCount: 1 }),
      ...(isHeld && { modifiers: ['leftbuttondown' as const] })
    })
  }

  /** Puts a page in another window. It runs on: the view is hidden and drawn again, never made again. */
  const moveTo = (entry: View, name: string | null, win: BrowserWindow): void => {
    leaveFullscreen(entry)
    entry.view.setVisible(false)
    if (entry.attached) windowOf(entry)?.contentView.removeChildView(entry.view)
    entry.window = name
    entry.placed = null
    win.contentView.addChildView(entry.view)
    entry.attached = true
    options.onViewRaised?.(name)
  }

  const attach = (entry: View): void => {
    const win = windowOf(entry)
    if (win === null || entry.attached) return
    win.contentView.addChildView(entry.view)
    entry.attached = true
    options.onViewRaised?.(entry.window)
  }

  /**
   * A page that asked for the whole screen, given it.
   *
   * Electron makes the **window** fullscreen and leaves the view where it was:
   * measured on 43.3.0, the view kept its 800x500 inside a 2560x1440 window.
   * So the view is sized to the window here, raised above every other view,
   * and kept the window's size while it stays; the pane's own reports are set
   * aside until the page lets go (`bounds`). The top 36px are the page's too:
   * a fullscreen window has no title bar for the window controls to sit in.
   * Escape is Chromium's and needs nothing here.
   */
  const enterFullscreen = (entry: View): void => {
    const win = windowOf(entry)
    if (win === null || entry.fullscreen !== null) return
    const fill = (): void => {
      if (win.isDestroyed()) return
      const { width, height } = win.getContentBounds()
      // Adding a view its parent already holds raises it to the top.
      if (entry.attached) {
        win.contentView.addChildView(entry.view)
        options.onViewRaised?.(entry.window)
      }
      entry.view.setBounds({ x: 0, y: 0, width, height })
      entry.view.setBorderRadius(0)
      entry.view.setVisible(true)
    }
    entry.fullscreen = { window: win, fill }
    win.on('resize', fill)
    fill()
  }

  /** The page let go of the screen, or is going: the view goes back where the pane had it. */
  const leaveFullscreen = (entry: View): void => {
    if (entry.fullscreen === null) return
    const { window: win, fill } = entry.fullscreen
    entry.fullscreen = null
    if (win.isDestroyed()) return
    win.off('resize', fill)
    const placed = entry.placed
    if (placed === null) {
      entry.view.setVisible(false)
      return
    }
    entry.view.setBounds({ x: placed.x, y: placed.y, width: placed.width, height: placed.height })
    entry.view.setBorderRadius(placed.radius)
    entry.view.setVisible(placed.visible)
  }

  /** An agent's input events, delivered so that none of them is read as the user's key or press. */
  const asAgent = (entry: View, send: () => void): void => {
    entry.agentInput += 1
    try {
      send()
    } finally {
      entry.agentInput -= 1
    }
  }

  /**
   * The popup windows browser views have open, keyed by their `webContents.id`.
   *
   * A popup is not one of the window's pages and deliberately has no entry in `views`: it has no
   * pane, no address bar, no console and no panel. What it does
   * have is the thing that made it necessary - a live `window.opener` back to
   * the page that opened it - and everything the desktop asks of a browser view:
   * an entry in the `exempt` registry so the app-global guard knows it, and a
   * `will-navigate` that goes through `browserReachAllows` with its owner's
   * restrictions.
   *
   * Keyed by web-contents id because that is what both guards are asked about.
   */
  const popups = new Map<number, { window: BrowserWindow; ownerViewId: number }>()

  /** Popups a given view is holding. The cap counts these. */
  const popupsOf = (viewId: number): number =>
    [...popups.values()].filter((popup) => popup.ownerViewId === viewId).length

  /**
   * The view a web-contents id belongs to: the view itself, or - for a popup
   * that opens another popup, which chained sign-ins do - the view that owns
   * the popup. One answer, so a popup is held to its owner's reach however
   * deep the chain goes.
   */
  const openerFor = (webContentsId: number): View | null => {
    for (const entry of views.values()) {
      if (entry.webContentsId === webContentsId && contentsOf(entry) !== null) return entry
    }
    const popup = popups.get(webContentsId)
    if (popup === undefined) return null
    return views.get(popup.ownerViewId) ?? null
  }

  const destroy = (entry: View, tellTheWindow: boolean): void => {
    // Idempotent, because it now has three callers that can race: the pane's
    // close button, a render process that died, and a page that closed itself.
    // Telling the window twice would be a second `browser:closed` for a page
    // that is already gone.
    if (!views.has(entry.id)) return
    stopRetry(entry)
    if (entry.fullscreen !== null) {
      leaveFullscreen(entry)
      // A page closed while it had the screen - Ctrl+W, or the page closing
      // itself - would leave the window fullscreen with nothing in it.
      const win = windowOf(entry)
      if (win !== null && win.isFullScreen()) win.setFullScreen(false)
    }
    views.delete(entry.id)
    exempt.delete(entry.webContentsId)
    const win = windowOf(entry)
    if (entry.attached && win !== null) {
      try {
        win.contentView.removeChildView(entry.view)
      } catch {
        // The window is on its way out; there is nothing to detach from.
      }
    }
    entry.attached = false
    const wc = contentsOf(entry)
    if (wc !== null) {
      if (wc.isDevToolsOpened()) wc.closeDevTools()
      wc.close()
    }
    if (tellTheWindow) options.onClosed(entry.id)
  }

  /**
   * A view, on new web contents or - `adopt` - on the ones Chromium made for a
   * page's `window.open`. Adopted contents were made with `viewPreferences()`
   * too: `windowOpen` hands them over as the override.
   */
  const create = (
    project: string | null,
    openedBy: BrowserOpener | null = null,
    adopt?: WebContents
  ): View => {
    const view = new WebContentsView(
      adopt === undefined ? { webPreferences: viewPreferences() } : { webContents: adopt }
    )
    // Registered here, in the constructor path, so that by the time the guard in
    // `index.ts` runs its listener - which is when a navigation is attempted,
    // not when it was attached - this id is known.
    exempt.add(view.webContents.id)

    const entry: View = {
      id: nextId++,
      view,
      webContentsId: view.webContents.id,
      project,
      sent: new Set(),
      console: [],
      problem: null,
      refused: null,
      pending: null,
      retry: null,
      width: 'full',
      find: null,
      findRequest: null,
      openedBy,
      attached: false,
      parked: openedBy !== null,
      openerEnded: false,
      heldToAgents: false,
      byHand: false,
      sharedWith: null,
      agentInput: 0,
      agentWheels: 0,
      fullscreen: null,
      window: null,
      placed: null,
      icon: null,
      iconOrigin: null,
      iconTurn: 0
    }
    views.set(entry.id, entry)

    const wc = view.webContents

    /*
     * The ground the page paints on.
     *
     * Foreign ground (DESIGN.md 6): the view's own ground is the page's, and
     * the desktop has no business tinting it. Clear while the view is an empty new
     * page, so it does not flash white on a dark canvas before anything has
     * loaded - and white from the first navigation on, which is the ground
     * every browser gives a page that sets none. Left clear, a page with no
     * background of its own - plain HTML, a dev server's raw JSON - was the desktop's
     * canvas with black text on it, and a page in fullscreen had the desktop's whole
     * window showing through it.
     */
    view.setBackgroundColor('#00000000')
    let grounded = false
    // A new view paints nothing until the window has said where it goes. The
    // alternative is a view at whatever bounds Electron defaults to, over
    // the app, for the frame between construction and the first report. An
    // agent's view is primed and then hidden instead - see `primeAgentView`.
    view.setBounds({ x: 0, y: 0, width: 0, height: 0 })
    view.setVisible(false)
    // A load just set its sign-in cookies; Chromium alone would write them
    // within 30 seconds, and a crash in between would lose them.
    wc.on('did-stop-loading', () => writeCookies(browserSession().cookies))

    wc.on('page-title-updated', (_event, title) => {
      if (entry.openedBy === null) {
        try {
          options.history.retitle(wc.getURL(), title)
        } catch {
          // As in `remember`: never the page's problem.
        }
      }
      announce(entry)
    })
    wc.on('did-start-loading', () => announce(entry))
    // A load can end with nothing committed and no failure reported - a 204,
    // a response turned into a download, `stop()` - and then only this says
    // so (measured on 43.3.0). Whatever was pending is not coming.
    wc.on('did-stop-loading', () => {
      if (!wc.isLoading()) entry.pending = null
      announce(entry)
    })

    /*
     * Which navigation the pending address belongs to.
     *
     * `initiator` is the frame that started a navigation, and is absent for
     * one the browser started: `loadURL`, back and forward (measured on
     * 43.3.0: undefined for `loadURL`, the page's frame for a link click and
     * for `location =`). So a start with no initiator at the pending address is
     * the load `load()` asked for - adopted at Chromium's spelling of it - and
     * any other main-frame start replaces it: a link, a form, a script, or the
     * browser going somewhere else.
     */
    wc.on('did-start-navigation', (details) => {
      if (entry.pending === null || !details.isMainFrame || details.isSameDocument) return
      if (details.initiator == null && sameAddress(details.url, entry.pending)) {
        entry.pending = details.url
        return
      }
      entry.pending = null
      announce(entry)
    })
    // A redirect of the pending load is where it is going now. Only a
    // browser-started navigation's redirect moves it: a page's own navigation
    // cleared the pending address when it started, and its redirect is never
    // a reason to put an address in the bar.
    wc.on('did-redirect-navigation', (details) => {
      if (entry.pending === null || !details.isMainFrame || details.isSameDocument) return
      if (details.initiator != null) return
      entry.pending = details.url
      announce(entry)
    })

    /*
     * A navigation that **arrived somewhere**.
     *
     * `httpResponseCode` is the discriminator and it is load-bearing. Chromium
     * commits an *error page* when a load fails, which is a main-frame
     * navigation like any other - so this fires for a connection that was
     * refused, and without the guard it would cancel the retry that had just
     * been scheduled and write the address that failed into the list of places
     * the pane has been. A real response carries a status; an error page
     * carries `-1`.
     *
     * Caught by `BR-24` on its first run: the page still arrived eventually,
     * because the retry that was cancelled had already fired - so the only
     * visible symptom was a pane that never said it was waiting. A probe that
     * had only asked "did it connect in the end" would have passed.
     */
    wc.on('did-navigate', (_event, url, httpResponseCode) => {
      entry.pending = null
      // Another site's page is not this one's icon, and one still being
      // fetched for the old site is dropped when it lands. The same site keeps
      // its icon until the new page reports one, so moving around a site does
      // not flash the globe between pages.
      if (originOf(url) !== entry.iconOrigin) {
        entry.iconTurn += 1
        setIcon(entry, null, null)
      }
      if (!grounded) {
        grounded = true
        view.setBackgroundColor('#ffffff')
      }
      if (httpResponseCode <= 0) {
        announce(entry)
        return
      }
      stopRetry(entry)
      entry.problem = null
      entry.refused = null
      entry.find = null
      // No title yet: the document has only just committed, and the title it
      // says arrives on `page-title-updated`.
      remember(entry, url, null)
      announce(entry)
    })
    /*
     * The page's icon. Chromium names candidates, best first, and fetches
     * nothing for us; `favicons` picks one the page's reach allows and fetches
     * it through the partition. An icon that lands after the page reported
     * another, or went to another site, is dropped.
     */
    wc.on('page-favicon-updated', (_event, candidates) => {
      entry.iconTurn += 1
      const turn = entry.iconTurn
      const origin = originOf(wc.getURL())
      void favicons
        .iconFor(candidates, (url) => browserReachAllows(url, ...restrictionsFor(entry)).allowed)
        .then((icon) => {
          if (entry.iconTurn !== turn || !views.has(entry.id)) return
          setIcon(entry, icon, origin)
        })
    })

    wc.on('did-navigate-in-page', (_event, url, isMainFrame) => {
      if (isMainFrame) {
        // Only the pending navigation arriving (a hash on the same page) ends
        // it. The old page's `pushState` or hash change - a router, a
        // scroll-spy - while the new one loads is not that load committing.
        if (entry.pending !== null && sameAddress(url, entry.pending)) entry.pending = null
        // The same document, so its title is already said; `getTitle` falls
        // back to the address for a page without one, which is no title.
        const title = wc.getTitle()
        remember(entry, url, title === url ? null : title)
      }
      announce(entry)
    })

    wc.on('did-fail-load', (_event, errorCode, errorDescription, validatedURL, isMainFrame) => {
      if (!isMainFrame) return
      // A load a newer navigation replaced is not a failure, and painting it as
      // one would put an error on the pane every time somebody types fast. Nor
      // is what is pending touched: it is the newer navigation's.
      if (errorCode === ERR_ABORTED) return
      // The bar goes back to the committed address, which after a failure is
      // the address that failed: Chromium commits its error page there.
      entry.pending = null
      log(entry, {
        level: 'error',
        message: `${errorDescription} (${String(errorCode)}) loading ${validatedURL}`,
        source: validatedURL,
        line: 0
      })
      if (errorCode === ERR_CONNECTION_REFUSED) {
        scheduleRetry(entry, validatedURL)
        return
      }
      stopRetry(entry)
      entry.problem = certificateSentence(errorDescription, validatedURL)
      announce(entry)
    })

    /*
     * The console, generalised from the artifact capture in `content.ts`.
     *
     * The shape is checked rather than assumed, for the reason that one gives:
     * a future Electron that stopped populating these fields would make this
     * listener silently record nothing, and a console panel that is empty
     * because there was nothing to say looks exactly like one that is empty
     * because it stopped listening. An unrecognised event is recorded.
     */
    wc.on('console-message', (event) => {
      if (typeof event.level !== 'string' || typeof event.message !== 'string') {
        log(entry, {
          level: 'error',
          message: `console-message arrived in a shape Floti does not recognise: ${JSON.stringify(
            Object.keys(event)
          )}`,
          source: 'floti',
          line: 0
        })
        return
      }
      log(entry, {
        level: event.level,
        message: event.message,
        source: typeof event.sourceId === 'string' ? event.sourceId : '',
        line: typeof event.lineNumber === 'number' ? event.lineNumber : 0
      })
      announce(entry)
    })

    wc.on('found-in-page', (_event, result) => {
      // A search typed over by the next keystroke can still answer after it.
      if (entry.find === null || result.requestId !== entry.findRequest) return
      entry.find = {
        query: entry.find?.query ?? '',
        matches: result.matches,
        active: result.activeMatchOrdinal
      }
      announce(entry)
    })

    wc.on('devtools-opened', () => announce(entry))
    wc.on('devtools-closed', () => announce(entry))

    /*
     * The browser's keys, pressed with the caret in the page.
     *
     * Keys typed into a page go to that page's process, so the window never
     * sees them, and Ctrl+W in a page that did nothing was the clearest way the
     * pane felt like something other than a browser. Main reads them here,
     * before the page does, from the table both sides share
     * (`shared/browserKeys.ts`), swallows the ones that are the browser's, and
     * hands the command to the window, which owns the panels, the find field and
     * the address bar - giving the window the keyboard first when the answer is
     * drawn there. An agent's keys (`agentInput`) and every other key are the
     * page's; a held key repeats only where repeating means something.
     */
    wc.on('before-input-event', (event, input) => {
      if (entry.agentInput === 0) options.onPageInput?.(input.type)
      if (input.type !== 'keyDown' || entry.agentInput > 0) return
      if (options.onPageKey?.(wc, event, input) === true) return
      const command = browserKeyCommand(input, platform)
      if (command === null) return
      // Escape is the browser's only while there is a load to stop. Otherwise
      // it is the page's - a dialog, a menu, a game - and in fullscreen it is
      // Chromium's way out, whether or not anything is loading.
      if (command === 'stop' && (!wc.isLoading() || entry.fullscreen !== null)) return
      event.preventDefault()
      if (input.isAutoRepeat && !COMMANDS_THAT_REPEAT.has(command)) return
      if (COMMANDS_FOR_THE_WINDOW.has(command)) {
        windowOf(entry)?.webContents.focus()
      }
      options.onCommand({ id: entry.id, command })
    })

    // A person's press in the page; an agent's click (`agentInput`) is not one.
    wc.on('before-mouse-event', (event, mouse) => {
      if (entry.agentInput > 0) return
      options.onPageInput?.(mouse.type)
      const win = holdsDivider && entry.window === null ? windowOf(entry) : null
      if (win !== null) {
        passToDivider(event, mouse, win)
        return
      }
      if (mouse.type === 'mouseDown') options.onPagePress?.(entry.id)
    })

    // The wheel raises neither event above.
    wc.on('input-event', (_event, input) => {
      if (input.type !== 'mouseWheel') return
      if (entry.agentWheels > 0) entry.agentWheels -= 1
      else options.onPageInput?.(input.type)
    })

    wc.on('enter-html-full-screen', () => enterFullscreen(entry))
    wc.on('leave-html-full-screen', () => leaveFullscreen(entry))

    // A page whose render process died leaves a view that paints nothing and
    // answers nothing. The page goes with it rather than sitting there.
    wc.on('render-process-gone', () => {
      destroy(entry, true)
    })

    /*
     * And a page that closed **itself**.
     *
     * `window.close()` is not an edge case: it is the last thing every OAuth
     * popup does, and a page the desktop gave a panel can do it as freely as one
     * in a window. Chromium destroys the web contents and Electron leaves
     * `view.webContents` undefined - so without this listener the entry stayed
     * in `views` with nothing behind it, and the next thing to touch it threw.
     * Through `browser:bounds`, which is a send and therefore has nothing to
     * reject, that throw was an uncaught main-process exception and Electron's
     * own error dialog; through every invoke it was a rejection the renderer
     * swallowed, leaving a blank pane that refused every address without ever
     * saying why.
     *
     * `destroyed` rather than `closed`: `closed` is the page's *request*, and
     * this has to be the fact. The page goes, exactly as it does for a render
     * process that died, and for the same reason - there is no page left.
     */
    wc.once('destroyed', () => {
      destroy(entry, true)
    })

    /*
     * A popup this page opened, once Electron has actually made it.
     *
     * The window-open handler decided *whether* - it is the only thing that can,
     * since it is the one Electron asks - but it never sees the window, so
     * everything that has to be true of a popup is arranged here: the id goes
     * into the `exempt` registry so the app-global `will-navigate` guard can
     * find it, the popup goes into `popups` so that guard is answered with the
     * **owner's** reach, and both are given up the moment the window closes.
     *
     * Registering here rather than in the handler is safe for the one
     * navigation that happens in between: a `window.open`'s initial URL is
     * browser-initiated, so Chromium does not emit `will-navigate` for it, and
     * it has already been through `browserReachAllows` in the handler. Every
     * redirect after it - which is all of an OAuth flow - arrives here first.
     */
    wc.on('did-create-window', (child, details) => {
      registerPopup(entry, child, details.url, null)
    })

    attach(entry)
    return entry
  }

  /**
   * Everything a popup window is held to, applied to the window Electron made.
   *
   * The partition carries most of it already - permissions denied, downloads
   * refused and handed to the system browser, self-signed certificates accepted
   * for loopback and nowhere else - because those are session handlers and a
   * popup is on the same session. What is left is per-window.
   */
  const registerPopup = (owner: View, child: BrowserWindow, url: string, opener: BrowserWindow | null): void => {
    const cwc = child.webContents
    exempt.add(cwc.id)
    popups.set(cwc.id, { window: child, ownerViewId: owner.id })

    child.setMenu(null)

    /*
     * A popup this popup opened: a chained sign-in, where the account picker
     * opens the provider's own window. Electron emits `did-create-window` on
     * the contents that called `window.open`, which is this popup and not the
     * view, so without this listener the second window was made but never
     * registered, and the guard refused every redirect inside it. It joins
     * under the same owner, so it is held to that page's reach and counted
     * toward that page's cap, however deep the chain goes.
     */
    cwc.on('did-create-window', (grandchild: BrowserWindow, details: { url: string }) => {
      registerPopup(owner, grandchild, details.url, child)
    })

    /*
     * The address, in the title bar, always.
     *
     * A popup has no address bar - that is what makes it a popup - and a window
     * asking for a password with nothing on it saying where it came from is the
     * shape of every credential phish there has ever been. The desktop cannot give it
     * an address bar without giving it a panel, so it puts the host where the
     * window does have room. `preventDefault` because the page sets this title
     * on every navigation and would otherwise take the host straight back off.
     */
    const retitle = (): void => {
      if (child.isDestroyed() || cwc.isDestroyed()) return
      const host = hostOf(cwc.getURL())
      const title = cwc.getTitle()
      child.setTitle(host === '' ? title : title === '' ? host : `${host} - ${title}`)
    }
    cwc.on('page-title-updated', (event) => {
      event.preventDefault()
      retitle()
    })
    cwc.on('did-navigate', retitle)
    retitle()

    /*
     * What the pane says about it.
     *
     * A popup is a window the user did not open by hand, so the page it came
     * from names it - and names it again when it goes, because "the sign-in
     * window closed" is the event the page is waiting for and the one worth
     * seeing in the console when it does not work.
     */
    // The URL from the open itself, not from the web contents: at
    // `did-create-window` the child has not navigated yet and `getURL()` is
    // empty, which made this line read "opened a popup window for ".
    log(owner, {
      level: 'info',
      message: `opened a popup window for ${url}`,
      source: url,
      line: 0
    })
    /*
     * Whether the person is in this popup, kept from the window's own focus
     * events. Only a popup that has the keyboard when it closes hands it back:
     * one the user left for a terminal, their phone or another app closes
     * without moving anything, so a sign-in that finishes on its own (or a
     * page, or an agent, closing the popup through its handle) never switches
     * the strip or raises Floti over what the user is in.
     */
    let hasKeyboard = child.isFocused()
    child.on('focus', () => {
      hasKeyboard = true
    })
    child.on('blur', () => {
      hasKeyboard = false
    })
    /*
     * Decided when the close starts, before the window is torn down: an OS
     * may take the keyboard off a window it is destroying (macOS resigns key),
     * and that `blur` would read as the person having left. The web contents'
     * `close` is the first signal of both a page's `window.close()` and the
     * window's X button, ahead of `closed` and of any `blur` (measured on
     * Electron 43.8.10, Windows). The event is Electron's own and not in its
     * typings, hence the plain emitter. A window destroyed outright gives no
     * `close`, nor would an Electron that dropped it, and then the flag as it
     * stands decides.
     */
    let closingWithKeyboard: boolean | null = null
    ;(cwc as unknown as NodeJS.EventEmitter).once('close', () => {
      closingWithKeyboard = hasKeyboard
    })

    child.on('closed', () => {
      exempt.delete(cwc.id)
      popups.delete(cwc.id)
      log(owner, { level: 'info', message: 'the popup window closed', source: 'floti', line: 0 })
      if (closingWithKeyboard ?? hasKeyboard) returnFromPopup(owner, opener)
    })
  }

  /**
   * Where the keyboard goes when a popup that had it closes: back to what
   * opened it, as a browser does. A popup opened by a popup that is still open
   * hands it to that window. Otherwise the page that opened the chain comes to
   * the front and takes the keyboard, so the page that was
   * waiting for the sign-in is the one in front when it finishes. Nothing,
   * when that page is gone: a popup also closes because the page that opened it
   * did.
   */
  const returnFromPopup = (owner: View, opener: BrowserWindow | null): void => {
    if (opener !== null && !opener.isDestroyed()) {
      opener.focus()
      return
    }
    if (views.get(owner.id) !== owner) return
    const wc = contentsOf(owner)
    if (wc === null) return
    options.onOpened({ state: state(owner), after: null, background: false })
    windowOf(owner)?.focus()
    wc.focus()
  }

  /** The web contents of a page or popup this host holds, by id, or null when they are gone. */
  const contentsById = (webContentsId: number): WebContents | null => {
    const popup = popups.get(webContentsId)
    if (popup !== undefined) {
      if (popup.window.isDestroyed()) return null
      const wc = popup.window.webContents
      return wc.isDestroyed() ? null : wc
    }
    for (const entry of views.values()) {
      if (entry.webContentsId === webContentsId) return contentsOf(entry)
    }
    return null
  }

  /**
   * Give an agent's view a viewport, then take it off the screen.
   *
   * See `AGENT_PRIME_MS`. The size is the window's, floored at
   * `AGENT_VIEW_SIZE`, so a page an agent opens lays out at something a page is
   * normally laid out at rather than at whatever the user happens to have
   * dragged the window to - and `y` clears the title bar for the same reason
   * `bounds()` clamps it, since this rectangle really is on screen for a
   * moment.
   *
   * Awaited by the caller **before** anything is loaded, which is what keeps
   * that moment empty.
   */
  /** The window's content size, floored at the size a page expects. */
  const agentSize = (): { width: number; height: number } => {
    const win = options.window()
    const content = win !== null && !win.isDestroyed() ? win.getContentBounds() : null
    return {
      width: Math.max(AGENT_VIEW_SIZE.width, content?.width ?? 0),
      height: Math.max(AGENT_VIEW_SIZE.height, content?.height ?? 0)
    }
  }

  /**
   * Step one: full size, on screen, and all but `AGENT_PEEK` of it clipped away
   * by the window's own edge.
   */
  const showAgentView = (entry: View): void => {
    const win = options.window()
    const content = win !== null && !win.isDestroyed() ? win.getContentBounds() : null
    const size = agentSize()
    entry.view.setBounds({
      x: Math.max(0, (content?.width ?? size.width) - AGENT_PEEK),
      y: Math.max(TITLEBAR_HEIGHT, (content?.height ?? size.height) - AGENT_PEEK),
      ...size
    })
    entry.view.setVisible(true)
  }

  /** Step two: once the document has painted, off the screen and up to size. */
  const primeAgentView = async (entry: View): Promise<void> => {
    const deadline = Date.now() + AGENT_PRIME_MAX_MS
    for (;;) {
      await new Promise((resolve) => setTimeout(resolve, 120))
      const wc = contentsOf(entry)
      if (wc === null) return
      if (!wc.isLoading()) break
      if (Date.now() > deadline) break
    }
    // A couple of frames past the load, so the paint the whole prime is for has
    // actually happened rather than been scheduled.
    await new Promise((resolve) => setTimeout(resolve, 120))
    if (contentsOf(entry) === null) return
    // `parked` is cleared by `bounds()`, so a user who brought this page to the
    // front during the prime keeps it: the window's rectangle wins over this.
    if (!entry.parked) return
    entry.view.setVisible(false)
    // Position only. The **size** has been right since before the load, which
    // is the reason nothing has to be propagated to a hidden renderer: measured
    // on Electron 43.3.0, `setBounds` on a view that is not visible does not
    // reach it, so a view loaded small and enlarged afterwards keeps the small
    // viewport for ever.
    entry.view.setBounds({ x: 0, y: TITLEBAR_HEIGHT, ...agentSize() })
  }

  /**
   * A page's `target="_blank"`, plain `window.open` or middle click, as a page
   * in the browser.
   *
   * Electron hands over the web contents Chromium already made for the new
   * page (`createWindow`), and the view **adopts** them rather than loading
   * the address into new ones. That is what keeps a sign-in working: the new
   * page has `window.opener`, and the `window.open` that made it got a live
   * handle back. Loading the address fresh - what this did before - gave the
   * page neither, so a library reported a blocked popup or never heard back,
   * and its next attempt opened another page. Measured on Electron 43.3.0.
   *
   * A middle click arrives with no web contents: Chromium opens those from
   * the link itself, with no opener to keep, so that one is loaded here.
   *
   * The page belongs to whoever the opening one belonged to. A page an agent
   * opened that opens another has produced another of the agent's pages, in
   * the background, and the agent is the one that can tidy it up.
   */
  const adoptPage = (
    opener: View,
    url: string,
    background: boolean,
    guest: WebContents | undefined
  ): WebContents => {
    const entry = create(opener.project, opener.openedBy, guest)
    entry.heldToAgents = opener.heldToAgents
    const agent = opener.openedBy !== null
    if (agent) showAgentView(entry)
    // Placed before anything is loaded: the load announces the page, and a
    // window that heard of it that way first would draw it at the end of the
    // strip for a frame.
    options.onOpened({ state: state(entry), after: opener.id, background: background || agent })
    if (guest === undefined) load(entry, url)
    if (agent) void primeAgentView(entry)
    // Electron checks that what comes back is the contents it handed over.
    return entry.view.webContents
  }

  /** The cap, said on the page that tried to open one more. */
  const refuseOverCap = (entry: View, url: string): WindowOpenHandlerResponse => {
    entry.problem = `A page tried to open another, but Floti holds at most ${String(BROWSER_TABS_MAX)} web pages. Close one first.`
    log(entry, {
      level: 'warning',
      message: `window.open(${url}) refused: ${String(BROWSER_TABS_MAX)} web pages is the cap`,
      source: url,
      line: 0
    })
    announce(entry)
    return { action: 'deny' }
  }

  const host: BrowserHost & InternalHost = {
    // A popup counts, and has to: the guard in `index.ts` asks `owns` first,
    // and a popup this host did not claim would be answered by nothing and
    // prevented - which is every redirect of the sign-in it was opened for.
    owns(webContentsId) {
      return openerFor(webContentsId) !== null
    },

    noteSent(webContentsId, url) {
      for (const entry of views.values()) if (entry.webContentsId === webContentsId) entry.sent.add(withoutPart(url))
    },

    isPage(webContentsId) {
      for (const entry of views.values()) {
        if (entry.webContentsId === webContentsId) return contentsOf(entry) !== null
      }
      return false
    },

    allowNavigation(webContentsId, url) {
      const entry = openerFor(webContentsId)
      if (entry === null) return false
      /*
       * The intersection, in the second of its two places.
       *
       * `will-navigate` is what a *page* does - a link, a redirect, a
       * `location.href` an agent set through `browser_evaluate`. For a page a
       * session opened, the agent's restriction applies to that too, or
       * `browserMcpLocalOnly` would be a rule about the tool names rather
       * than about where the agent's pages may go. Both calls compose through
       * `agentReach`, so the two cannot drift.
       *
       * The pane's own navigation does not come through here at all -
       * Electron does not emit `will-navigate` for `loadURL` - which is why
       * "the pane may still go there by hand" stays true on the same page.
       *
       * A popup arrives here as its **owner**, which is what `openerFor`
       * answers, so a sign-in window is held to the reach of the page that
       * opened it and a refusal is said on that page - the only surface a popup
       * has to say anything on.
       */
      return mayGo(entry, url, restrictionsFor(entry))
    },

    allowRedirect(webContentsId, url) {
      const entry = openerFor(webContentsId)
      if (entry === null) return false
      // An address the user gave by hand goes where the pane may, and so do its redirects.
      const isByHand = entry.byHand && entry.pending !== null && entry.webContentsId === webContentsId
      return mayGo(entry, url, isByHand ? [reach()] : restrictionsFor(entry))
    },

    windowOpen(webContentsId, details) {
      const entry = openerFor(webContentsId)
      if (entry === null) return { action: 'deny' }
      const { url, disposition } = details

      /*
       * The reach rule, before anything is created.
       *
       * Same call, same composition as `load` and `allowNavigation`: a popup
       * can never take a page somewhere the page that opened it could not go,
       * and an agent's page composes `agentReach` here too.
       */
      const decision = browserReachAllows(url, ...restrictionsFor(entry))
      if (!decision.allowed) {
        entry.problem = decision.problem
        log(entry, {
          level: 'error',
          message: `window.open(${url}) refused: ${decision.problem ?? 'out of reach'}`,
          source: url,
          line: 0
        })
        announce(entry)
        return { action: 'deny' }
      }

      /*
       * A window, but only for what a window means.
       *
       * `new-window` with features is a `window.open` that asked for a size or
       * for `popup`, which is a popup and nothing else - a sign-in dialog, a
       * picker, a payment sheet. `target="_blank"`, a plain `window.open` and a
       * middle click arrive as `foreground-tab` and `background-tab`, and those
       * get panels. A shift-click is `new-window` with no features: a page,
       * because nothing in it asked for a dialog's shape.
       *
       * A page an agent opened gets a window only while a person is in it:
       * the page that asked has the keyboard, the same test `pageMay` puts to
       * a permission. That is a person signing in on a page an agent left
       * them, and they get the popup a browser would give. An agent driving
       * its page in the background never has the keyboard, so it cannot put a
       * window on the user's screen: its `window.open` gets another of its
       * pages, with the opener kept, which is the surface `browser_tabs` and
       * `browser_close` already describe.
       */
      const personIsIn = (): boolean => contentsById(webContentsId)?.isFocused() === true
      const wantsWindow =
        disposition === 'new-window' &&
        details.features.trim() !== '' &&
        (entry.openedBy === null || personIsIn())
      if (!wantsWindow) {
        if (views.size >= BROWSER_TABS_MAX) return refuseOverCap(entry, url)
        return {
          action: 'allow',
          // A page outlives the page that opened it, as a tab does in any
          // browser. A popup does not - see below.
          outlivesOpener: true,
          overrideBrowserWindowOptions: { webPreferences: viewPreferences() },
          createWindow: (made) =>
            adoptPage(
              entry,
              url,
              disposition === 'background-tab',
              // Not in Electron's type, and documented: the contents Chromium
              // made for the page, absent for a middle click.
              (made as { webContents?: WebContents }).webContents
            )
        }
      }

      if (popupsOf(entry.id) >= BROWSER_POPUPS_MAX) {
        entry.problem = `This page already has ${String(BROWSER_POPUPS_MAX)} popup windows open, the most one page can have. Close one first.`
        log(entry, {
          level: 'warning',
          message: `window.open(${url}) refused: ${String(BROWSER_POPUPS_MAX)} popups is the cap`,
          source: url,
          line: 0
        })
        announce(entry)
        return { action: 'deny' }
      }

      const asked = parseWindowFeatures(details.features)
      const win = windowOf(entry)
      return {
        action: 'allow',
        // The popup goes when the page that opened it goes. A sign-in window
        // outliving the page it belongs to is a window nothing can close and
        // nothing can explain.
        outlivesOpener: false,
        overrideBrowserWindowOptions: {
          width: clamp(asked.width ?? POPUP_DEFAULT.width, POPUP_MIN.width, POPUP_MAX.width),
          height: clamp(asked.height ?? POPUP_DEFAULT.height, POPUP_MIN.height, POPUP_MAX.height),
          ...(win !== null ? { parent: win } : {}),
          autoHideMenuBar: true,
          minimizable: false,
          maximizable: false,
          fullscreenable: false,
          // The list every page gets: a popup that inherited its posture from
          // a default would be a second posture, moving when Electron moves.
          webPreferences: viewPreferences()
        }
      }
    },

    noteDownload(url: string) {
      for (const entry of views.values()) {
        entry.problem = `Floti does not download files. ${url} opened in your own browser.`
        log(entry, {
          level: 'warning',
          message: `download refused and handed to the system browser: ${url}`,
          source: url,
          line: 0
        })
        announce(entry)
      }
    },

    availability,

    open({ url, project, forAgent, was }) {
      if (!availability.available) return { state: null, problem: BROWSER_OFF_PROBLEM }
      if (views.size >= BROWSER_TABS_MAX) {
        return {
          state: null,
          problem: `Floti holds at most ${String(BROWSER_TABS_MAX)} web pages. Close one first.`
        }
      }
      const entry = create(project ?? null)
      entry.heldToAgents = forAgent === true
      // No address is a legitimate new tab: the caret goes in the address bar
      // and nothing is fetched, which is what a new-tab button should do.
      const wanted =
        url ??
        (project === undefined || project === null
          ? undefined
          : settings().browserProjectUrls[project.toLowerCase()])
      if (wanted === undefined) return { state: state(entry), problem: null }
      const resolved = resolveBrowserAddress(wanted)
      if (resolved.url === null) {
        entry.problem = resolved.problem
        entry.refused = refusedAddress(wanted)
        return { state: announce(entry), problem: resolved.problem }
      }
      const before = was === undefined ? undefined : closed.get(was)
      const next = load(entry, resolved.url, false, before?.url === resolved.url ? before : null)
      return { state: next, problem: next.problem }
    },

    navigate(id, input) {
      const entry = viewFor(id)
      if (entry === null) return null
      // The address bar is the one caller that searches: a phrase becomes the
      // engine's results address here, and `load` holds that to the reach rule
      // like any other.
      const resolved = resolveBrowserAddress(input, settings().browserSearch)
      if (resolved.url === null) {
        stopRetry(entry)
        entry.problem = resolved.problem
        entry.refused = refusedAddress(input)
        // Nothing was fetched: with searching off, a phrase produces a sentence
        // and no request at all.
        return announce(entry)
      }
      entry.heldToAgents = false
      return load(entry, resolved.url, true)
    },

    back(id) {
      const entry = viewFor(id)
      if (entry === null) return null
      const wc = contentsOf(entry)
      // Pending is replaced only when a navigation starts: with nowhere to go
      // back to, the load in flight is still the one the bar shows.
      if (wc !== null && wc.navigationHistory.canGoBack()) {
        entry.pending = null
        wc.navigationHistory.goBack()
      }
      return announce(entry)
    },

    forward(id) {
      const entry = viewFor(id)
      if (entry === null) return null
      const wc = contentsOf(entry)
      if (wc !== null && wc.navigationHistory.canGoForward()) {
        entry.pending = null
        wc.navigationHistory.goForward()
      }
      return announce(entry)
    },

    reload(id, hard) {
      const entry = viewFor(id)
      if (entry === null) return null
      stopRetry(entry)
      entry.problem = null
      entry.pending = null
      const wc = contentsOf(entry)
      if (wc === null) return announce(entry)
      if (hard) wc.reloadIgnoringCache()
      else wc.reload()
      return announce(entry)
    },

    stop(id) {
      const entry = viewFor(id)
      if (entry === null) return null
      // The quiet reconnect is a load too: stopping it says nothing is coming.
      if (entry.retry !== null) entry.problem = null
      stopRetry(entry)
      entry.pending = null
      contentsOf(entry)?.stop()
      return announce(entry)
    },

    focus(id) {
      const entry = viewFor(id)
      if (entry !== null) contentsOf(entry)?.focus()
    },

    close(id) {
      const entry = viewFor(id)
      if (entry === null) return
      const history = contentsOf(entry)?.navigationHistory
      const at = history?.getEntryAtIndex(history.getActiveIndex())
      if (at !== undefined && at !== null && !entry.sent.has(withoutPart(at.url))) {
        closed.set(id, at)
        if (closed.size > CLOSED_MAX) closed.delete(closed.keys().next().value!)
      }
      destroy(entry, false)
    },

    states(id) {
      if (id === undefined) return [...views.values()].map(state)
      const entry = viewFor(id)
      return entry === null ? [] : [state(entry)]
    },

    async evaluate(id, source) {
      const live = liveFor(id)
      if (live === null) return { ok: false, value: '', error: 'That web page is gone.' }
      try {
        // `true` for a user gesture, because an expression typed into a console
        // is one - without it a page's own `requestFullscreen`-shaped APIs
        // reject and the panel would report a browser policy as a page error.
        const answer: unknown = await live.wc.executeJavaScript(source, true)
        return { ok: true, value: describeValue(answer), error: null }
      } catch (err) {
        return { ok: false, value: '', error: err instanceof Error ? err.message : String(err) }
      }
    },

    devtools(id) {
      const live = liveFor(id)
      if (live === null) return null
      const { entry, wc } = live
      if (wc.isDevToolsOpened()) wc.closeDevTools()
      // Detached, deliberately: a docked DevTools is a second rectangle inside
      // the window whose size the desktop would then have to keep out of the
      // placeholder's bounds, which is the bounds-sync problem twice.
      else wc.openDevTools({ mode: 'detach' })
      return announce(entry)
    },

    find(id, query, forward) {
      const live = liveFor(id)
      if (live === null) return
      const { entry, wc } = live
      if (query === '') {
        wc.stopFindInPage('clearSelection')
        entry.find = null
        announce(entry)
        return
      }
      /*
       * `findNext: true` **starts** a search, despite the name, and `false`
       * steps through the one already running (Electron's own docs). So a
       * changed query is a new search and the same query again is a step.
       * This was inverted once, and every first search was sent as a step
       * through a search that never started: zero matches, always.
       *
       * And the page is **not** focused. The caret is in the pane's find field
       * and has to stay there; focusing the view sent every keystroke after
       * the first into the page instead.
       */
      const starting = entry.find?.query !== query
      if (starting) entry.find = { query, matches: 0, active: 0 }
      entry.findRequest = wc.findInPage(query, { forward, findNext: starting })
    },

    stopFind(id) {
      const live = liveFor(id)
      if (live === null) return
      live.wc.stopFindInPage('clearSelection')
      live.entry.find = null
      // The find field is closing, and the caret goes back to the page it was
      // searching, as it does in every browser. Never while searching - see
      // `find` - only once the field is gone.
      live.wc.focus()
      announce(live.entry)
    },

    zoom(id, level) {
      const live = liveFor(id)
      if (live === null) return null
      live.wc.setZoomLevel(Math.max(-3, Math.min(3, level)))
      return announce(live.entry)
    },

    width(id, width) {
      const entry = viewFor(id)
      if (entry === null) return null
      entry.width = width
      return announce(entry)
    },

    async clearStorage(id) {
      const entry = viewFor(id)
      if (entry === null) return null
      await browserSession().clearStorageData()
      log(entry, {
        level: 'info',
        message: 'Cleared cookies and storage for the browser profile.',
        source: 'floti',
        line: 0
      })
      return announce(entry)
    },

    suggest(text) {
      return suggestBrowserAddresses(options.history.entries(), text, settings().browserSearch)
    },

    forget(url) {
      options.history.remove(url)
    },

    clearHistory() {
      options.history.clear()
      closed.clear()
    },

    /*
     * The page as it is now, for the window to paint where the view was while
     * something is drawn over it. A native view cannot sit under a menu, so it
     * stands down for one (`useBrowsers`); without this the page vanished every
     * time the overflow menu opened. PNG rather than JPEG, so text in the still
     * is the page's text and not an approximation of it.
     */
    async snapshot(id) {
      const live = liveFor(id)
      if (live === null) return null
      try {
        const image = await live.wc.capturePage()
        return image.isEmpty() ? null : image.toDataURL()
      } catch {
        return null
      }
    },

    entries(id) {
      return viewFor(id)?.console ?? []
    },

    bounds(payload) {
      const entry = viewFor(payload.id)
      const name = payload.window ?? null
      const win = windowNamed(name)
      // A report for a window that has gone since says nothing about the one the page went back to.
      if (entry === null || win === null) return
      // The pane reports its rectangle on every ResizeObserver tick, and this
      // is a send: a throw here has no reply to reject into and becomes an
      // uncaught main-process exception, which is Electron's own error dialog
      // once per tick. See `contentsOf`.
      if (contentsOf(entry) === null) return
      if (entry.window !== name) moveTo(entry, name, win)

      /*
       * CSS pixels to DIPs.
       *
       * `setBounds` is in DIPs and the placeholder measured itself in CSS
       * pixels, and the two are equal only at zoom factor 1. Converted rather
       * than asserted, because the window's zoom is a thing a person can change
       * with Ctrl+= and a view that silently drifted from its placeholder would
       * be a seam nobody could explain. The factor is read here because the
       * window is the side that has it.
       */
      const zoom = win.webContents.getZoomFactor()
      const x = Math.round(payload.x * zoom)
      const width = Math.round(payload.width * zoom)
      const wantedY = Math.round(payload.y * zoom)
      const wantedHeight = Math.round(payload.height * zoom)

      /*
       * And the title bar.
       *
       * The window hides the native frame and lets Windows draw the min/max/
       * close buttons in the top 36px (see `chrome.ts`). A native view is above
       * all of that, so a view whose rectangle reached into those pixels would
       * be a view sitting on top of the close button. The renderer's layout
       * already puts the placeholder well below it; this is the guarantee, not
       * the layout.
       */
      const top = TITLEBAR_HEIGHT
      const y = Math.max(top, wantedY)
      const height = Math.max(0, wantedHeight - (y - wantedY))

      // The page has the whole screen. What the pane says now is about a window
      // laid out at that size; where the view goes back to is where it was.
      if (entry.fullscreen !== null) return

      // The window has a pane for this page, so it is no longer parked and never
      // will be again: from here it hides and shows like every other view.
      entry.parked = false
      const radius = Math.round(payload.radius * zoom)
      entry.placed = { x, y, width, height, radius, visible: payload.visible }
      entry.view.setBounds({ x, y, width, height })
      entry.view.setBorderRadius(radius)
      /*
       * Hiding, and every reason for it, folded into one boolean by the window.
       *
       * `setVisible(false)` rather than parking the view outside the window,
       * and the spike above is why that choice is available: it leaves the page
       * capturable, scriptable and clickable, which is what M17 needs of a page
       * nobody is looking at. It also stops the view painting, which parking
       * does not, so it is the one of the two that is actually a *hide*.
       */
      entry.view.setVisible(payload.visible)
    },

    dividerHeld(held) {
      holdsDivider = held
    },

    leaveWindow(name) {
      const home = windowNamed(null)
      if (home === null) return
      for (const entry of views.values()) if (entry.window === name && contentsOf(entry) !== null) moveTo(entry, null, home)
    },

    shutdown() {
      // Popups first. Each is a child of the app window and would be closed
      // with it anyway, but a sign-in window still on screen while the app is
      // going down is a window nothing owns.
      for (const popup of [...popups.values()]) {
        if (!popup.window.isDestroyed()) popup.window.destroy()
      }
      popups.clear()
      for (const entry of [...views.values()]) destroy(entry, false)
    },

    // -----------------------------------------------------------------------
    // The agent surface
    // -----------------------------------------------------------------------

    async openFor(opener, url) {
      if (!availability.available) return { state: null, problem: BROWSER_OFF_PROBLEM }
      if (views.size >= BROWSER_TABS_MAX) {
        return {
          state: null,
          problem: `Floti is already holding ${String(
            BROWSER_TABS_MAX
          )} web pages, which is the cap. Close one of yours with browser_close, or ask the user to close one of theirs.`
        }
      }
      const entry = create(null, opener)
      showAgentView(entry)
      // At the end of the strip and behind the page in front: an agent opening
      // a page is no reason to take the user's page away from them. Placed
      // before the load announces it, as `adoptPage` does.
      options.onOpened({ state: state(entry), after: null, background: true })
      const next = load(entry, url)
      await primeAgentView(entry)
      return { state: next, problem: next.problem }
    },

    navigateFor(opener, id, url) {
      const entry = viewFor(id)
      if (entry === null) return { state: null, problem: unknownTab(id) }
      const drives = entry.openedBy?.key === opener.key || entry.sharedWith?.opener.key === opener.key
      if (!drives) return { state: null, problem: notYours(id, entry, opener) }
      const next = load(entry, url)
      return { state: next, problem: next.problem }
    },

    closeFor(opener, id) {
      const entry = viewFor(id)
      if (entry === null) return { closed: false, problem: unknownTab(id) }
      // A shared page is still the user's: it was shared to be read and
      // driven, and closing it is theirs.
      if (entry.openedBy?.key !== opener.key) return { closed: false, problem: notYours(id, entry, opener) }
      // `true`, so the window is told: an agent-opened page has a panel like
      // any other, and one left painting nothing would be one the user has to
      // close by hand.
      destroy(entry, true)
      return { closed: true, problem: null }
    },

    openerOf(id) {
      return viewFor(id)?.openedBy ?? null
    },

    sharedWith(id) {
      return viewFor(id)?.sharedWith?.opener ?? null
    },

    share(id, session) {
      const entry = viewFor(id)
      if (entry === null) return null
      if (entry.openedBy !== null) return state(entry)
      if (session === null) {
        entry.sharedWith = null
        return announce(entry)
      }
      const opener = options.sessionOpener(session)
      if (opener === null) return state(entry)
      entry.sharedWith = { opener, session }
      return announce(entry)
    },

    shareTargets: () => options.shareTargets(),

    revoke(key) {
      for (const entry of views.values()) {
        const shared = entry.sharedWith?.opener.key === key
        const opened = entry.openedBy?.key === key && !entry.openerEnded
        if (shared) entry.sharedWith = null
        if (opened) entry.openerEnded = true
        if (shared || opened) announce(entry)
      }
    },

    viewport(id) {
      const live = liveFor(id)
      if (live === null) return null
      const bounds = live.entry.view.getBounds()
      return {
        width: bounds.width,
        height: bounds.height,
        zoom: live.wc.getZoomFactor()
      }
    },

    async capturePng(id) {
      const live = liveFor(id)
      if (live === null) return null
      /*
       * The **view's own** `capturePage`, and that distinction is the whole of
       * why this method exists rather than a `nativeImage` built in the caller.
       *
       * `window.webContents.capturePage()` - which every driver in this
       * repository uses, and the obvious thing to reach for - cannot see a
       * `WebContentsView` at all: measured during M16 with the page plainly on
       * screen, it returned zero of the page's pixels in every state. A native
       * child view is composited beside the window's web contents rather than
       * into it. So a screenshot tool built on the window would have handed
       * back a picture of a hole, forever, and looked like it worked.
       */
      const image = await live.wc.capturePage()
      const size = image.getSize()
      return { width: size.width, height: size.height, png: image.toPNG() }
    },

    async pointer(id, x, y, opts) {
      const live = liveFor(id)
      if (live === null) return
      const at = {
        x: Math.round(x),
        y: Math.round(y),
        button: opts?.button ?? ('left' as const),
        clickCount: opts?.clickCount ?? 1
      }
      const wc = live.wc
      // The move first. A page that only reacts on hover - a menu, a control
      // that arms itself - has had no pointer over it at all otherwise, and a
      // press arriving out of nowhere is not the sequence a person produces.
      asAgent(live.entry, () => {
        wc.sendInputEvent({ type: 'mouseMove', x: at.x, y: at.y })
        wc.sendInputEvent({ type: 'mouseDown', ...at })
        wc.sendInputEvent({ type: 'mouseUp', ...at })
      })
      await settle()
    },

    async hover(id, x, y) {
      const live = liveFor(id)
      if (live === null) return
      asAgent(live.entry, () => {
        live.wc.sendInputEvent({ type: 'mouseMove', x: Math.round(x), y: Math.round(y) })
      })
      await settle()
    },

    async scroll(id, x, y, dx, dy) {
      const live = liveFor(id)
      if (live === null) return
      const at = { x: Math.round(x), y: Math.round(y) }
      const wc = live.wc
      // Bounded, so that wheels a page never took leave few of the user's unread.
      live.entry.agentWheels = Math.min(live.entry.agentWheels + 2, AGENT_WHEELS_MAX)
      // The pointer goes there first: a wheel scrolls what is under it.
      asAgent(live.entry, () => {
        wc.sendInputEvent({ type: 'mouseMove', ...at })
        wc.sendInputEvent({
          type: 'mouseWheel',
          ...at,
          // A wheel's delta is the wheel's direction, the opposite of the
          // page's: a positive delta scrolls up and left. Precise, as a
          // touchpad reports, so the page moves by exactly this much at once
          // rather than easing through an animation the next read would race.
          deltaX: -Math.round(dx),
          deltaY: -Math.round(dy),
          hasPreciseScrollingDeltas: true,
          canScroll: true
        })
      })
      await settle()
    },

    async typeInto(id, text) {
      const live = liveFor(id)
      if (live === null) return
      const wc = live.wc
      for (const ch of text) {
        // The same three events `bridge.ts` sends, and for the same measured
        // reason: Chromium inserts text only when a `char` follows a `keyDown`,
        // and without the shift modifier a capital arrives lower-cased.
        const shifted = ch !== ch.toLowerCase() && ch === ch.toUpperCase()
        const modifiers = shifted ? (['shift'] as const) : ([] as const)
        asAgent(live.entry, () => {
          wc.sendInputEvent({ type: 'keyDown', keyCode: ch, modifiers: [...modifiers] })
          wc.sendInputEvent({ type: 'char', keyCode: ch, modifiers: [...modifiers] })
          wc.sendInputEvent({ type: 'keyUp', keyCode: ch, modifiers: [...modifiers] })
        })
        await new Promise((resolve) => setTimeout(resolve, 8))
      }
      await settle()
    },

    async press(id, key, modifiers = []) {
      const live = liveFor(id)
      if (live === null) return
      const wc = live.wc
      const mods = [...modifiers]
      // The page's key, even when it is one of the browser's: an agent
      // pressing Ctrl+W is driving the page, not closing the user's page.
      asAgent(live.entry, () => {
        wc.sendInputEvent({ type: 'keyDown', keyCode: key, modifiers: mods })
        // Only for an unmodified printable key, or Ctrl+A would insert an "a".
        if (/^[\x20-\x7e]$/.test(key) && !mods.some((m) => m === 'control' || m === 'alt')) {
          wc.sendInputEvent({ type: 'char', keyCode: key, modifiers: mods })
        }
        wc.sendInputEvent({ type: 'keyUp', keyCode: key, modifiers: mods })
      })
      await settle()
    }
  }

  hosts.add(host)
  app.once('will-quit', () => hosts.delete(host))
  return host
}

/** The most wheel events of an agent's that are waited for in one page. */
const AGENT_WHEELS_MAX = 20

/**
 * Long enough for the page to have run its handler.
 *
 * A tool that returned the instant the event was posted would let the next call
 * read the page before it had reacted, and the model would see a click that did
 * nothing. 120ms is what M16's click probe used and measured working.
 */
const settle = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 120))

/** The two refusals a tool makes about a page, as whole sentences. */
const unknownTab = (id: number): string =>
  `There is no web page ${String(id)} in Floti. Call browser_tabs to see what is open.`

const notYours = (id: number, entry: View, asking: BrowserOpener): string =>
  entry.openedBy !== null
    ? `Web page ${String(id)} belongs to the session "${entry.openedBy.name}". A session may only drive the pages it opened itself and the ones the user shares with it.`
    : entry.sharedWith?.opener.key === asking.key
      ? `Web page ${String(id)} is the user's. They shared it with this session to read and drive, and closing it is theirs.`
      : `Web page ${String(id)} was opened by the user and is not shared with this session. Open your own with browser_open, or ask the user to share it from the Share button in Floti's browser bar.`

/**
 * What a value evaluated to, as a string the panel can print.
 *
 * `executeJavaScript` already refuses to return anything that will not cross
 * the process boundary, so by the time a value gets here it is JSON-shaped or
 * `undefined`. What is left is making that readable: `undefined` has to be
 * distinguishable from the empty string, and an object has to be legible
 * without a viewer.
 */
function describeValue(value: unknown): string {
  if (value === undefined) return 'undefined'
  if (value === null) return 'null'
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value, null, 2) ?? String(value)
  } catch {
    return String(value)
  }
}

/**
 * A load failure as a sentence, with the certificate case spelled out.
 *
 * A certificate error is the one failure where the honest message has to say
 * that there is no way past it, because every other browser offers one. The desktop
 * does not: the exception is loopback and nothing else, and there is no button.
 */
function certificateSentence(description: string, url: string): string {
  if (description.startsWith('ERR_CERT') || description.includes('CERT_')) {
    return `${url} has a certificate Floti does not accept (${description}). Open it in your own browser if you trust it.`
  }
  return `${url} could not be loaded: ${description}.`
}
