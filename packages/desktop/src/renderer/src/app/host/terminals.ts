import { HostRefusedError, type HostConnection, type HostSubscription } from '../../../../shared/host/client'
import type { PlainTerminal } from '../../../../shared/host/protocol'
import type { TerminalStreams } from '../../../../shared/host/streams'
import type { LocalEvents } from './events'
import type { HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * Plain terminals: each shell runs on the
 * host and its terminal is carried on a stream over the window's own
 * connection, so a page that has just loaded draws the shell's screen as it is
 * and then streams.
 *
 * A folder's own shell is the host's to find again: it reattaches every open
 * of that folder to the one shell. A terminal tab has a shell of its own, which
 * outlives a reload of the page; the shells this window's tabs had are kept in
 * its session storage, which a reload keeps, and given back to the first asks
 * for their folder, one each, before any new shell is opened.
 */

/** Where the window keeps its terminal tabs' shells across a reload: its session storage. */
export interface ShellShelf {
  read(): string | null
  write(text: string): void
}

export interface TerminalsAdapterDeps {
  link: HostReach
  /** The connection now, or null between connections. */
  current: () => HostConnection | null
  streams: TerminalStreams
  events: LocalEvents
  shelf: ShellShelf | null
  log: (line: string) => void
}

interface Shell {
  id: number
  path: string
  shell: string
}

const SHELF_KEY_VERSION = 1

function readShelf(shelf: ShellShelf | null): Shell[] {
  const text = shelf?.read() ?? null
  if (text === null) return []
  try {
    const parsed = JSON.parse(text) as { version?: unknown; shells?: unknown }
    if (parsed.version !== SHELF_KEY_VERSION || !Array.isArray(parsed.shells)) return []
    return parsed.shells.filter(
      (shell): shell is Shell =>
        typeof shell === 'object' &&
        shell !== null &&
        typeof (shell as Shell).id === 'number' &&
        typeof (shell as Shell).path === 'string' &&
        typeof (shell as Shell).shell === 'string'
    )
  } catch {
    return []
  }
}

const samePath = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()

/** The plain terminals open on one host, whichever device opened them. */
export interface HostTerminals {
  /** The host's list, or null until it has said one. One that cannot (before protocol 4.23) never does. */
  open: readonly PlainTerminal[] | null
  /** The terminals drawn in this window, in a tab of their own or on a project's page. */
  here: ReadonlySet<number>
  /** This device's key on that host, as `openedBy` names a device. */
  device: string | null
}

/** The terminals adapter, and the word on a shell's stream the host closed. */
export type TerminalsAdapter = HostAdapter & {
  /** The host's terminals now, the same object until they change. */
  terminals(): HostTerminals
  /** Calls `listener` whenever `terminals` changes; returns the stop. */
  onTerminals(listener: () => void): () => void
  streamClosed(id: number, reason: string | null, connectionEnded: boolean): void
}

export function createTerminalsAdapter(deps: TerminalsAdapterDeps): TerminalsAdapter {
  const { link, streams } = deps
  /** The shells this page shows, by id; `separate` ones are terminal tabs'. */
  const open = new Map<number, Shell & { separate: boolean }>()
  /** Terminal tabs' shells the last page had and this one has not asked for yet. */
  let waiting = readShelf(deps.shelf)
  let subscription: HostSubscription | null = null
  /** Shells asked for while the host refused the window, each waiting for the next connection. */
  let refusedWaiters: Array<(connection: HostConnection) => void> = []

  /**
   * The connection to open a shell on. While the host refuses this window's
   * protocol (a protocol-1.x host before Restart host to update replaces it),
   * a tab's shell waits for the host that connects next rather than failing:
   * the tab mounted once, and its shell is opened, or the folder's shell the
   * keeper kept running is reattached, when the carried host connects.
   */
  const reached = (): Promise<HostConnection> =>
    link.connection().catch((error: unknown) => {
      if (!(error instanceof HostRefusedError)) throw error
      return new Promise<HostConnection>((resolve) => {
        refusedWaiters.push(resolve)
      })
    })

  const keep = (): void => {
    if (deps.shelf === null) return
    const separate = [...open.values()].filter((shell) => shell.separate)
    const shells = [...separate, ...waiting].map(({ id, path, shell }) => ({ id, path, shell }))
    deps.shelf.write(JSON.stringify({ version: SHELF_KEY_VERSION, shells }))
  }

  /**
   * Each shell's size as its terminal here last asked, kept while there is no
   * connection: a terminal reports its size only when its grid changes, so one
   * asked for between connections is sent once its stream is opened again.
   */
  const sizes = new Map<number, { cols: number; rows: number }>()

  let listed: HostTerminals = { open: null, here: new Set(), device: null }
  const listListeners = new Set<() => void>()
  const list = (change: Partial<HostTerminals>): void => {
    listed = { ...listed, ...change }
    for (const listener of [...listListeners]) listener()
  }
  let listing: HostSubscription | null = null
  /** Asks waiting to hear what is open on the host, or that it cannot say. */
  let listWaiters: Array<() => void> = []
  const listHeard = (): void => {
    const waiters = listWaiters
    listWaiters = []
    for (const resolve of waiters) resolve()
  }
  let listSilent = false
  const heardList = (): Promise<void> =>
    listed.open !== null || listSilent ? Promise.resolve() : new Promise((resolve) => listWaiters.push(resolve))

  /** The terminals whose size the user took back here from another device, by the connection that asked. */
  const taken = new Map<number, HostConnection>()

  const carry = (shell: Shell & { separate: boolean }): void => {
    open.set(shell.id, shell)
    list({ here: new Set(open.keys()) })
    if (shell.separate) keep()
    streams.open('pterm:data', shell.id)
  }

  const drop = (id: number): void => {
    open.delete(id)
    taken.delete(id)
    list({ here: new Set(open.keys()) })
    sizes.delete(id)
    streams.close('pterm:data', id)
  }

  const failed = (channel: string) => (error: unknown) =>
    deps.log(`host: ${channel} was not taken (${(error as Error).message})`)

  link.onConnected((connection) => {
    listing?.unsubscribe()
    listSilent = false
    const { device } = connection.welcome
    const heard = (terminals: readonly PlainTerminal[]): void => {
      list({ open: terminals, device: device ?? null })
      listHeard()
    }
    listing = connection.subscribe('pterm:list', {
      snapshot: heard,
      event: heard,
      error: (error) => {
        listSilent = true
        listHeard()
        deps.log(`host: pterm:list ended (${error.message})`)
      }
    })
    subscription?.unsubscribe()
    // Each shell is carried afresh on this connection, drawn from the host's redraw.
    for (const id of open.keys()) {
      streams.close('pterm:data', id)
      streams.open('pterm:data', id)
      const size = sizes.get(id)
      if (size !== undefined) connection.request('pterm:resize', { id, ...size }).catch(failed('pterm:resize'))
    }
    subscription = connection.subscribe('pterm:exit', {
      event: ({ id, exitCode }) => {
        if (waiting.some((shell) => shell.id === id)) {
          waiting = waiting.filter((shell) => shell.id !== id)
          keep()
        }
        if (!open.has(id)) return
        const separate = open.get(id)?.separate === true
        drop(id)
        if (separate) keep()
        deps.events.tell('pterm:exit', { id, exitCode })
      },
      error: (error) => deps.log(`host: pterm:exit ended (${error.message})`)
    })
    const waiters = refusedWaiters
    refusedWaiters = []
    for (const resolve of waiters) resolve(connection)
  })

  // A host that went without a stop or a quit leaves its shells running in its
  // session keeper: each keeps its screen, takes no input while there is no
  // stream, and is carried again from the next host's redraw once the window
  // reconnects (above). One the next host does not have is lost (`streamClosed`).

  /**
   * The host closed a shell's stream. With a reason, it would not carry it: the
   * shell is not there (it went with its keeper), so the window is told it is
   * lost. An ordinary end is `pterm:exit`'s, and a close with the connection
   * waits for the next one.
   */
  const streamClosed = (id: number, reason: string | null, connectionEnded: boolean): void => {
    if (connectionEnded || reason === null || !open.has(id)) return
    const separate = open.get(id)?.separate === true
    drop(id)
    if (separate) keep()
    deps.events.tell('pterm:exit', { id, exitCode: null, lost: true })
  }

  return {
    streamClosed,
    terminals: () => listed,
    onTerminals: (listener) => {
      listListeners.add(listener)
      return () => listListeners.delete(listener)
    },
    requests: {
      'pterm:open': async (request) => {
        const separate = request.separate === true
        // Every shell's stream is opened on the window's connection, so that is
        // reached before a kept shell is taken: two asks then take two shells.
        const connection = await reached()
        const { join } = request
        if (join !== undefined) {
          await heardList()
          const there = listed.open?.find((terminal) => terminal.id === join)
          if (listed.open !== null && there === undefined) throw new Error('That terminal has ended.')
          waiting = waiting.filter((shell) => shell.id !== join)
          const shell = there?.shell ?? ''
          carry({ id: join, path: request.path, shell, separate: true })
          return { id: join, shell, requested: null, problem: null }
        }
        const kept = separate ? waiting.find((shell) => samePath(shell.path, request.path)) : undefined
        if (kept !== undefined) {
          waiting = waiting.filter((shell) => shell !== kept)
          carry({ ...kept, separate })
          return { id: kept.id, shell: kept.shell, requested: null, problem: null }
        }
        const asked = { path: request.path, cols: request.cols, rows: request.rows, shell: request.shell ?? null }
        let opened = await connection.request('pterm:open', { ...asked, separate })
        // A folder's own shell that a tab here has joined stays that tab's: one terminal is drawn in one place.
        if (!separate && open.get(opened.id)?.separate === true) {
          opened = await connection.request('pterm:open', { ...asked, separate: true })
        }
        carry({ id: opened.id, path: request.path, shell: opened.shell, separate })
        return opened
      },
      'pterm:close': async ({ id, keep: leave }) => {
        const shell = open.get(id)
        if (shell === undefined) return
        const sized = taken.get(id)
        drop(id)
        if (shell.separate) keep()
        if (leave === true) {
          // The size asked for here goes back with the tab: nothing here draws it any more.
          if (sized !== undefined && sized === deps.current()) {
            await sized.request('pterm:giveSize', { id }).catch(failed('pterm:giveSize'))
          }
          return
        }
        await deps
          .current()
          ?.request('pterm:close', { id })
          .catch(failed('pterm:close'))
      },
      'pterm:shells': async () => (await link.connection()).request('pterm:shells', null),
      'pterm:checkShell': async ({ path }) => (await link.connection()).request('pterm:checkShell', { path })
    },
    sends: {
      'pterm:input': ({ id, data }) => streams.write('pterm:data', id, data),
      'pterm:resize': ({ id, cols, rows }) => {
        if (!open.has(id)) return
        sizes.set(id, { cols, rows })
        deps
          .current()
          ?.request('pterm:resize', { id, cols, rows })
          .catch(failed('pterm:resize'))
      },
      'pterm:takeSize': ({ id, cols, rows }) => {
        const connection = deps.current()
        if (connection === null || !open.has(id)) return
        sizes.set(id, { cols, rows })
        taken.set(id, connection)
        connection.request('pterm:takeSize', { id, cols, rows }).catch(failed('pterm:takeSize'))
      }
    },
    events: {
      'pterm:data': deps.events.listen('pterm:data'),
      'pterm:exit': deps.events.listen('pterm:exit')
    }
  }
}
