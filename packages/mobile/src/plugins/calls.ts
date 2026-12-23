/**
 * A page's calls, as the desktop's window answers them: the host has most of
 * them, and what concerns the phone is answered here, under the rules the host
 * leaves to its client (`shared/plugins/client-calls.ts` and `relay.ts`).
 *
 * A call is a plugin's word. Which plugin, page and host it is from is the
 * app's own knowledge of the page it opened, and is never read from the call.
 */
import type { PluginErrorCode, PluginInfo } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock } from '../runtime/ports'
import { type HostRuntime, RequestFailed } from '../runtime/types'
import { isPageName, type PageAddress } from './address'
import { type Touch, Taps } from './taps'
import type { CallAnswer } from './wrapper/messages'

export const LINK_URL_MAX = 2048
/** One tap, one page: a double tap is still one. */
export const LINK_SPACING_MS = 1000
export const TITLE_MAX = 120

export type Params = Readonly<Record<string, string | number | boolean>>

/** Another page of the plugin, over this one. */
export interface PageOpening {
  readonly name: string
  readonly params: Params
  readonly title: string | null
}

export interface PageCallsPorts {
  readonly host: Pick<HostRuntime, 'request' | 'state' | 'host'>
  readonly page: PageAddress
  readonly clock: Clock
  /** The plugin as its host last listed it, or null for one that is not on. */
  readonly plugin: () => PluginInfo | null
  readonly openPage: (page: PageOpening) => void
  readonly openLink: (url: string) => void
  /** Answers the page's call `id`. */
  readonly answer: (id: number, answer: CallAnswer) => void
  /** A call failed because the host is away. */
  readonly offline: () => void
  /** The page is what the user has before them: no other page, sheet or app is over it. */
  readonly inFront: () => boolean
  /** When the user last closed the plugin's ask for a secret, epoch ms, until it may ask again. */
  readonly secretRefusedAt: () => number | null
  /** It asks again, after a tap. */
  readonly secretAskedAgain: () => void
}

const NEEDS_TAP: ReadonlySet<string> = new Set(['sessions.start', 'open'])
/** What puts something before the user, which only the page they are looking at may. */
const NEEDS_FRONT: ReadonlySet<string> = new Set(['tabs.open', 'open', 'sessions.start', 'secrets.request'])

/** When each plugin of a host last opened a link. */
const linkOpened = new WeakMap<object, Map<string, number>>()

/** Every page's calls have ids of their own on the connection they share. */
let pages = 0

class Refused extends Error {
  constructor(
    readonly code: PluginErrorCode,
    message: string
  ) {
    super(message)
  }
}

export class PageCalls {
  readonly #ports: PageCallsPorts
  readonly #serial = ++pages
  readonly #taps = new Taps()
  /** What the host is answering, by the wrapper's id, with the method. */
  readonly #asked = new Map<number, string>()
  #ended = false

  constructor(ports: PageCallsPorts) {
    this.#ports = ports
  }

  /** Whether the page waits on the host for `method`: what the host asks the user for a page that does not was not asked by it. */
  waitsFor(method: string): boolean {
    return [...this.#asked.values()].includes(method)
  }

  call(id: number, method: string, args: readonly unknown[], touch: Touch): void {
    if (this.#ended) return
    try {
      // Taken before anything else is looked at: a call that is refused has used its tap.
      if (NEEDS_TAP.has(method) && !this.#taps.take(touch)) {
        throw new Refused('not-allowed', `floti.${method} needs a tap the user just made in the page`)
      }
      if (NEEDS_FRONT.has(method) && !this.#ports.inFront()) {
        throw new Refused('not-allowed', `floti.${method} needs the page to be the one on the screen`)
      }
      if (method === 'secrets.request') this.#askSecret(touch)
      if (method === 'tabs.open' || method === 'open') {
        if (method === 'open') this.#open(args)
        else this.#openTab(args)
        this.#ports.answer(id, { ok: true, value: undefined })
        return
      }
    } catch (error) {
      this.#ports.answer(id, failureOf(error))
      return
    }
    void this.#ask(id, method, args)
  }

  /** The user said no to this once. A page that asks again without being asked to would ask until they gave in. */
  #askSecret(touch: Touch): void {
    const refusedAt = this.#ports.secretRefusedAt()
    if (refusedAt === null) return
    if (touch.tapped <= refusedAt || !this.#taps.take(touch)) {
      throw new Refused('not-allowed', 'the user closed this; floti.secrets.request needs a new tap in the page')
    }
    this.#ports.secretAskedAgain()
  }

  /** The page called it off, or went away. */
  cancel(id: number): void {
    if (!this.#asked.delete(id)) return
    // Offline, its connection ended and the call with it.
    this.#ports.host.request('plugins:cancel', { callId: this.#idOf(id) }).catch(() => {})
  }

  end(): void {
    this.#ended = true
    for (const id of [...this.#asked.keys()]) this.cancel(id)
  }

  readonly #idOf = (id: number) => `${this.#serial}.${id}`

  async #ask(id: number, method: string, args: readonly unknown[]): Promise<void> {
    const { host, page } = this.#ports
    this.#asked.set(id, method)
    let answer: CallAnswer
    try {
      await arrival(host.state)
      // Called off while it waited.
      if (!this.#asked.has(id)) return
      const { plugin, surface } = page
      answer = await host.request('plugins:call', { plugin, surface, method, args: [...args], callId: this.#idOf(id) })
    } catch (error) {
      const away = error instanceof RequestFailed && error.kind === 'offline'
      if (away && this.#asked.has(id)) this.#ports.offline()
      answer = away
        ? { ok: false, code: 'unavailable', message: `Not connected to ${host.host.get().name}` }
        : failureOf(error)
    }
    if (this.#asked.delete(id)) this.#ports.answer(id, answer)
  }

  #openTab([name, given, options]: readonly unknown[]): void {
    const plugin = this.#ports.plugin()
    if (!plugin) throw new Refused('unavailable', 'the plugin is not enabled')
    const tab = isPageName(name) && Object.hasOwn(plugin.tabs, name) ? plugin.tabs[name] : undefined
    if (!isPageName(name) || !tab) throw new Refused('not-declared', `"${String(name)}" is not one of the tabs the manifest declares`)
    const params = given ?? {}
    const problem = paramsProblem(params)
    if (problem !== null) throw new Refused('invalid', problem)
    const title = titleOf(options)
    if (tab.mobile !== true) throw new Refused('not-allowed', `${tab.title} doesn’t open on a phone`)
    this.#ports.openPage({ name, params: params as Params, title })
  }

  #open([address]: readonly unknown[]): void {
    const { host, page, clock } = this.#ports
    const url = linkOf(address)
    let opened = linkOpened.get(host)
    if (!opened) linkOpened.set(host, (opened = new Map()))
    const now = clock.now()
    const last = opened.get(page.plugin)
    if (last !== undefined && Math.abs(now - last) < LINK_SPACING_MS) {
      throw new Refused('busy', 'this plugin opened a link a moment ago')
    }
    opened.set(page.plugin, now)
    this.#ports.openLink(url)
  }
}

/** Waits for a host that is being connected to for the first time, or again, to be here or away. */
function arrival(state: HostRuntime['state']): Promise<void> {
  if (state.get().state !== 'connecting') return Promise.resolve()
  return new Promise((resolve) => {
    const stop = state.subscribe(() => {
      if (state.get().state === 'connecting') return
      stop()
      resolve()
    })
  })
}

function failureOf(error: unknown): CallAnswer {
  if (error instanceof Refused) return { ok: false, code: error.code, message: error.message }
  return { ok: false, code: 'unavailable', message: error instanceof Error ? error.message : String(error) }
}

/** An `https` address with no user name or password in it, as `URL` spells it. */
function linkOf(value: unknown): string {
  if (typeof value !== 'string' || value.length > LINK_URL_MAX) {
    throw new Refused('invalid', `open needs an https address of at most ${LINK_URL_MAX} characters`)
  }
  let url: URL
  try {
    url = new URL(value)
  } catch {
    throw new Refused('invalid', `"${value}" is not an address`)
  }
  if (url.protocol !== 'https:') throw new Refused('invalid', `open takes https addresses only, not ${url.protocol}`)
  // A sign-in the user never saw being made.
  if (url.username !== '' || url.password !== '') {
    throw new Refused('invalid', 'an address with a user name or password in it cannot be opened')
  }
  return url.href
}

/** `tabs.open`'s options. `preview` is a desktop's: here a page is over the last one either way. */
function titleOf(options: unknown): string | null {
  if (options === undefined || options === null) return null
  if (typeof options !== 'object') throw new Refused('invalid', 'tab options must be an object')
  const { title, preview } = options as Record<string, unknown>
  if (preview !== undefined && typeof preview !== 'boolean') throw new Refused('invalid', 'preview is true or false')
  if (title === undefined || title === null) return null
  if (typeof title !== 'string' || title.trim() === '' || title.length > TITLE_MAX) {
    throw new Refused('invalid', `a tab title is 1-${TITLE_MAX} characters`)
  }
  return title.trim()
}

/** Why `value` is not a tab's parameters, or null when it is: as core's `pluginParamsProblem`. */
export function paramsProblem(value: unknown): string | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return 'expected parameters as an object'
  const entries = Object.entries(value as Record<string, unknown>)
  if (entries.length > 16) return `expected at most 16 parameters, got ${entries.length}`
  for (const [key, entry] of entries) {
    if (key.length > 64 || !/^[A-Za-z0-9_.-]+$/.test(key)) {
      return `parameter name ${JSON.stringify(key)} must be letters, digits, dots, dashes and underscores`
    }
    if (typeof entry === 'string') {
      if (entry.length > 512) return `parameter ${key} is longer than 512 characters`
    } else if (typeof entry === 'number') {
      if (!Number.isFinite(entry)) return `parameter ${key} must be a finite number`
    } else if (typeof entry !== 'boolean') {
      return `parameter ${key} must be a string, a number or true/false`
    }
  }
  return null
}
