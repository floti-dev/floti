/**
 * The app's own page around a plugin's: it holds the plugin's page in a frame
 * and passes on what it says, as the desktop's `relay.ts` does for the pages it
 * frames. It runs in the WebView and nowhere else (`build.mjs`).
 *
 * The frame is known by its window and its origin, not by anything it says:
 * its `HELLO` is answered, over the port that comes with it, with a port of its
 * own, and nothing else that reaches this window is read. A page is never asked which plugin it is.
 */
import { fromBuffer, toBuffer } from './buffer'
import type { FromWrapper, PageContext, ToWrapper } from './messages'

/** As `plugin-runtime/wire.ts` has them. */
export const HELLO = 'floti:hello'
export const CONNECT = 'floti:connect'
export const CONTEXT_PREFIX = 'floti:'

/** A page that loaded without saying `HELLO` within this long never will. */
export const LOAD_GRACE_MS = 1500
/** A navigation closes the port too. A page that is coming back says so within this long. */
export const CRASH_GRACE_MS = 2000
/** A page that has begun is shown by then, loaded or not. */
export const SHOWN_BY_MS = 1000

const METHOD_MAX = 64
const TITLE_MAX = 120
/** Events kept for a page with no port yet. */
const QUEUE_MAX = 64

/** What the app's `addWebMessageListener` puts in this page alone. */
export interface AppPort {
  postMessage(message: ArrayBuffer): void
  onmessage: ((event: { data: unknown }) => void) | null
}

export function installWrapper(win: Window, app: AppPort): void {
  const tell = (message: FromWrapper) => app.postMessage(toBuffer(message))

  let frame: HTMLIFrameElement | null = null
  let origin = ''
  let context: PageContext | null = null
  let theme: unknown = null
  let visible = false
  let port: MessagePort | null = null
  let hellos = 0
  let hellosAtLoad = 0
  let shown = false
  let lastCall = 0
  /** The page's own ids of its calls, by the ones the app knows, and back. */
  const calls = new Map<number, number>()
  const inPage = new Map<number, number>()
  let queue: unknown[] = []
  let callOff = () => {}

  const after = (ms: number, act: () => void) => {
    callOff()
    const timer = win.setTimeout(act, ms)
    callOff = () => win.clearTimeout(timer)
  }

  const show = () => {
    if (shown || frame === null) return
    shown = true
    frame.style.visibility = 'visible'
    tell({ t: 'page', state: 'shown' })
  }

  const disconnect = () => {
    for (const id of calls.keys()) tell({ t: 'cancel', id })
    calls.clear()
    inPage.clear()
    if (port === null) return
    port.onmessage = null
    port.close()
    port = null
  }

  const receive = (raw: unknown) => {
    if (typeof raw !== 'object' || raw === null) return
    const message = raw as Record<string, unknown>
    const id = message['id']
    switch (message['t']) {
      case 'call': {
        const { method, args } = message
        if (!isCallId(id) || typeof method !== 'string' || method.length > METHOD_MAX || !Array.isArray(args)) return
        // Already running under this id: a page reusing one gets nothing for it.
        if (inPage.has(id)) return
        const call = ++lastCall
        calls.set(call, id)
        inPage.set(id, call)
        tell({ t: 'call', id: call, method, args, active: win.navigator.userActivation?.isActive === true, at: Date.now() })
        return
      }
      case 'cancel': {
        const call = isCallId(id) ? inPage.get(id) : undefined
        if (call === undefined) return
        settled(call)
        tell({ t: 'cancel', id: call })
        return
      }
      case 'title': {
        const { title } = message
        if (title === null) tell({ t: 'title', title: null })
        else if (typeof title === 'string' && title.trim() !== '')
          tell({ t: 'title', title: title.trim().slice(0, TITLE_MAX) })
      }
    }
  }

  /** The page's id for `call`, which it hears of once. */
  const settled = (call: number): number | undefined => {
    const id = calls.get(call)
    calls.delete(call)
    if (id !== undefined) inPage.delete(id)
    return id
  }

  const connect = (answer: MessagePort) => {
    disconnect()
    callOff()
    hellos += 1
    const channel = new MessageChannel()
    const given = channel.port1
    port = given
    given.onmessage = (event) => {
      if (port === given) receive(event.data)
    }
    // The page's end went away: it navigated, or it ended.
    given.addEventListener('close', () => {
      if (port !== given) return
      disconnect()
      after(CRASH_GRACE_MS, () => tell({ t: 'page', state: 'ended' }))
    })
    answer.postMessage({ type: CONNECT, context, theme, visible, mac: false }, [channel.port2])
    for (const event of queue.splice(0)) given.postMessage(event)
    if (!shown) win.setTimeout(show, SHOWN_BY_MS)
  }

  const open = (message: ToWrapper & { t: 'open' }) => {
    if (frame !== null) return
    context = message.context
    theme = message.theme
    visible = message.visible
    origin = new URL(message.url).origin
    frame = win.document.createElement('iframe')
    // Its own origin keeps it out of this page. The sandbox takes what an
    // origin alone would allow: navigating the app, popups, dialogs, downloads.
    frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms')
    frame.setAttribute('allow', 'clipboard-write')
    frame.referrerPolicy = 'no-referrer'
    frame.name = `${CONTEXT_PREFIX}${JSON.stringify(context)}`
    frame.title = message.title
    // Until it has drawn, a frame is white.
    frame.style.visibility = 'hidden'
    frame.addEventListener('load', () => {
      if (hellos > hellosAtLoad) {
        hellosAtLoad = hellos
        show()
        return
      }
      after(LOAD_GRACE_MS, () => {
        if (hellos > hellosAtLoad) hellosAtLoad = hellos
        else tell({ t: 'page', state: 'notLoaded' })
      })
    })
    frame.src = message.url
    win.document.body.append(frame)
  }

  win.addEventListener('message', (event) => {
    const data = event.data as { type?: unknown } | null
    if (frame === null || event.source !== frame.contentWindow || event.origin !== origin) return
    const answer = event.ports[0]
    if (typeof data === 'object' && data?.type === HELLO && answer !== undefined) connect(answer)
  })

  app.onmessage = ({ data }) => {
    if (!(data instanceof ArrayBuffer)) return
    const message = fromBuffer(data) as ToWrapper
    if (message.t === 'open') {
      open(message)
    } else if (message.t === 'result') {
      const { id: call, ...answer } = message
      const id = settled(call)
      if (id !== undefined) port?.postMessage({ ...answer, id })
    } else {
      if (message.name === 'theme') theme = message.data
      if (message.name === 'visibility') visible = message.data === true
      if (port !== null) port.postMessage(message)
      // A page is told the last of these two as it connects.
      else if (message.name !== 'theme' && message.name !== 'visibility') queue = [...queue, message].slice(-QUEUE_MAX)
    }
  }
  tell({ t: 'ready' })
}

function isCallId(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value > 0
}
