import type { HostConnection, HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import type { DeviceActionResult, DevicesHostRef } from './devices'

/**
 * Settings > Computers & phones: the phones a host lets in by its own door, and the code
 * that adds one, over the window's own connection to that host.
 *
 * - The phones come from a `phones:state` subscription, whole on every
 *   change. A host too old for it refuses the subscription, which is heard as
 *   null: nothing about phones is shown there.
 * - A code (`phones:code`) works once, for ten minutes, and only while the
 *   connection that asked for it is open. `add` keeps one that works on
 *   screen: it asks for another when its time is over, or once the page has a
 *   new connection, and ends it when it is closed.
 * - A code lets whoever has it in, so it is never logged, and is held nowhere
 *   but in what `add` tells its listener.
 */

/** How long a code works on the host. */
export const PHONE_CODE_MS = 10 * 60_000
/** How long before that another is asked for, so none on screen has stopped working. */
const RENEW_BEFORE_MS = 30_000
/** How often a code's age is looked at. Its age is by the clock, which goes on while the computer sleeps. */
export const CODE_LOOK_MS = 5_000

/** A code as it is shown. */
export interface PhoneCode {
  text: string
  /** Its QR code: a row of modules each, `1` for a dark one. */
  rows: readonly string[]
}

/** Where adding a phone stands. */
export interface AddingPhone {
  /** Whether the host could not be reached from anywhere until this asked for a code. */
  turnsOnReach: boolean
  /** The code, once a phone can come with it. */
  code: PhoneCode | null
  /** Why there is no code, or why no phone can come with it. */
  problem: string | null
  /** The name of the phone that was added, after which there is no code any more. */
  added: string | null
}

export const NOTHING_YET: AddingPhone = { turnsOnReach: false, code: null, problem: null, added: null }

export interface AddPhone {
  /** Asks again after a problem. */
  retry(): void
  /** Ends the code; the listener hears nothing more. */
  close(): void
}

export interface Phones {
  /** The host's phones, first and after every change; null where it has none to tell of. Returns the stop. */
  watch(host: DevicesHostRef, listener: (phones: readonly P.AddedPhone[] | null) => void): () => void
  /** Shows a code on `host` until a phone was added or this is closed. */
  add(host: DevicesHostRef, listener: (adding: AddingPhone) => void): AddPhone
  /** Takes the phone with `id` off the host's list (`phones:remove`). */
  remove(host: DevicesHostRef, id: string): Promise<DeviceActionResult>
}

const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error))

export function createPhones(deps: { log: (line: string) => void }): Phones {
  return {
    watch(host, listener) {
      let stopped = false
      let subscription: HostSubscription | null = null
      const tell = (phones: readonly P.AddedPhone[] | null): void => {
        if (!stopped) listener(phones)
      }
      host.connection().then(
        (connection) => {
          if (stopped) return
          subscription = connection.subscribe('phones:state', {
            snapshot: tell,
            event: tell,
            error: () => tell(null)
          })
        },
        () => tell(null)
      )
      return () => {
        stopped = true
        subscription?.unsubscribe()
      }
    },

    add: (host, listener) => addPhone(host, listener, deps.log),

    async remove(host, id) {
      try {
        await (await host.connection()).request('phones:remove', { id })
        return { ok: true }
      } catch (error) {
        deps.log(`phones: removing a phone from a host failed (${messageOf(error)})`)
        return { ok: false, message: messageOf(error) }
      }
    }
  }
}

function addPhone(host: DevicesHostRef, listener: (adding: AddingPhone) => void, log: (line: string) => void): AddPhone {
  let over = false
  let now = NOTHING_YET
  let connection: HostConnection | null = null
  let subscriptions: HostSubscription[] = []
  /** Counts what was asked for, so only the last answer is taken. */
  let asked = 0
  let askedAt = 0
  let shown: PhoneCode | null = null
  let askProblem: string | null = null
  let route: P.RouteState | null = null
  /** When each phone on the list was added, as the list was before the first code. */
  let before: ReadonlyMap<string, string> | null = null

  const tell = (change: Partial<AddingPhone> = {}): void => {
    if (over) return
    // One that was on screen stays there while the host joins its relay again.
    const reachable = route?.joined === true || now.code !== null
    now = { ...now, code: reachable ? shown : null, problem: askProblem ?? route?.problem ?? null, ...change }
    listener(now)
  }

  const ask = (): void => {
    const to = connection
    if (to === null) return
    const mine = ++asked
    askedAt = Date.now()
    to.request('phones:code', null).then(
      ({ text, rows }) => {
        if (mine !== asked) return
        shown = { text, rows }
        askProblem = null
        tell()
      },
      (error: unknown) => {
        // A connection that ended is asked on again by the next one.
        if (mine !== asked || connection !== to) return
        log(`phones: a host gave no code (${messageOf(error)})`)
        shown = null
        askProblem = messageOf(error)
        tell()
      }
    )
  }

  const hearPhones = (phones: readonly P.AddedPhone[]): void => {
    if (before === null) {
      before = new Map(phones.map((phone) => [phone.id, phone.addedAt]))
      return
    }
    const known = before
    const added = phones.find((phone) => known.get(phone.id) !== phone.addedAt)
    if (added === undefined || over) return
    shown = null
    tell({ code: null, problem: null, added: added.name })
    end()
  }

  const hearRoute = (state: P.RouteState): void => {
    const first = route === null
    route = state
    tell(first ? { turnsOnReach: state.address === null && state.problem === null } : {})
  }

  const connect = (): void => {
    const mine = ++asked
    host.connection().then(
      (to) => {
        if (over || mine !== asked) return
        connection = to
        askProblem = null
        subscriptions = [
          // Before the code, so the list and the route are heard as they were.
          to.subscribe('phones:state', { snapshot: hearPhones, event: hearPhones, error: lost }),
          to.subscribe('route:state', { snapshot: hearRoute, event: hearRoute, error: lost })
        ]
        ask()
        void to.ended.then(() => {
          if (over || connection !== to) return
          connection = null
          subscriptions = []
          shown = null
          tell()
          connect()
        })
      },
      (error: unknown) => {
        if (over || mine !== asked) return
        askProblem = messageOf(error)
        tell()
      }
    )
  }
  const lost = (error: Error): void => log(`phones: following a host ended (${error.message})`)

  const look = setInterval(() => {
    const age = Date.now() - askedAt
    if (shown !== null && (age < 0 || age >= PHONE_CODE_MS - RENEW_BEFORE_MS)) ask()
  }, CODE_LOOK_MS)

  const end = (): void => {
    if (over) return
    over = true
    asked++
    clearInterval(look)
    for (const subscription of subscriptions) subscription.unsubscribe()
    // Also after a phone came: it may have come with another window's code.
    connection?.request('phones:codeEnd', null).catch((error: unknown) => {
      log(`phones: ending a code failed (${messageOf(error)})`)
    })
  }

  connect()
  return {
    retry: () => {
      if (over) return
      askProblem = null
      tell()
      if (connection === null) connect()
      else ask()
    },
    close: end
  }
}
