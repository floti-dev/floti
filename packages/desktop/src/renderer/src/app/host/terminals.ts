import { HostConnectionEnded, HostRefusedError, type HostConnection, type HostSubscription } from '../../../../shared/host/client'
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
 * Every shell this window opens is its own, never one another device or panel
 * has in the folder. The shells it had are kept in its session storage, which a reload keeps, and
 * given back to the first asks for their folder, one each, before any new shell
 * is opened.
 *
 * A host numbers its terminals from the start again when it starts anew, so a
 * terminal is known by its number and when it started together. After a
 * reconnect nothing is typed into one, sized or closed until the host's list
 * has said it is the same.
 */

/** Where the window keeps its terminal panels' shells across a reload: its session storage. */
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
  /** A terminal panel's, rather than the folder's one shell. */
  separate: boolean
  /** When it started, as its host says it; null until it has, and where it cannot. */
  startedAtMs: number | null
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
        typeof (shell as Shell).shell === 'string' &&
        typeof (shell as Shell).separate === 'boolean' &&
        // One whose start was never known could be any shell with its number.
        typeof (shell as Shell).startedAtMs === 'number'
    )
  } catch {
    return []
  }
}

const samePath = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()

/**
 * Whether `now`, which a host lists after the window connected to it again, is
 * the shell this window had under that number. A host lists no start only for
 * one that ran on in a session keeper older than it, through its own start.
 */
const ranOn = (shell: Shell, now: PlainTerminal | undefined): boolean =>
  now !== undefined &&
  (now.startedAtMs === null ? samePath(now.folder, shell.path) : now.startedAtMs === shell.startedAtMs)

/** The plain terminals open on one host, whichever device opened them. */
export interface HostTerminals {
  /** The host's list, or null until it has said one. One that cannot (before protocol 4.23) never does. */
  open: readonly PlainTerminal[] | null
  /** The terminals drawn in this window. */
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
  /** The shells this page shows, by id. */
  const open = new Map<number, Shell>()
  /** The shells of the connection before, until this one's host has said which it still has. */
  const unproven = new Map<number, Shell>()
  /** The shells the last page had and this one has not asked for yet. */
  let waiting = readShelf(deps.shelf)
  let subscription: HostSubscription | null = null
  /** Shells asked for while there was no host to ask, each waiting for the next connection. */
  let hostWaiters: Array<(connection: HostConnection) => void> = []

  /**
   * The connection to open a shell on. While the host refuses this window's
   * protocol (a protocol-1.x host before Restart host to update replaces it),
   * a panel's shell waits for the host that connects next rather than failing:
   * the panel mounted once, and its shell is opened, or the folder's shell the
   * keeper kept running is joined, when the carried host connects. A panel
   * (`waits`) waits the same way for a host that is not connected yet.
   */
  const reached = (waits: boolean): Promise<HostConnection> =>
    link.connection().catch((error: unknown) => {
      if (!waits && !(error instanceof HostRefusedError)) throw error
      const connection = deps.current()
      if (connection !== null) return connection
      return new Promise<HostConnection>((resolve) => {
        hostWaiters.push(resolve)
      })
    })

  const keep = (): void => {
    if (deps.shelf === null) return
    const shells = [...open.values(), ...waiting]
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
  /** Whether the host connected now has said what is open on it, or that it cannot. */
  let listSaid = false
  const heardList = (): Promise<void> =>
    listSaid ? Promise.resolve() : new Promise((resolve) => listWaiters.push(resolve))

  /** The terminals whose size the user took back here from another device, by the connection that asked. */
  const taken = new Map<number, HostConnection>()

  const carry = (shell: Shell): void => {
    open.set(shell.id, shell)
    list({ here: new Set(open.keys()) })
    keep()
    streams.open('pterm:data', shell.id)
  }

  const drop = (id: number): void => {
    open.delete(id)
    unproven.delete(id)
    keep()
    taken.delete(id)
    list({ here: new Set(open.keys()) })
    sizes.delete(id)
    streams.close('pterm:data', id)
  }

  const failed = (channel: string) => (error: unknown) =>
    deps.log(`host: ${channel} was not taken (${(error as Error).message})`)

  const lose = (id: number): void => {
    drop(id)
    deps.events.tell('pterm:exit', { id, exitCode: null, lost: true })
  }

  /**
   * Carries each shell of the connection before that the host still has, drawn
   * from its redraw, and says the others are lost. A host that cannot list its
   * terminals cannot say that a number is still the same shell.
   */
  const prove = (terminals: readonly PlainTerminal[] | null, connection: HostConnection): void => {
    const shells = [...unproven.values()]
    unproven.clear()
    for (const shell of shells) {
      const { id } = shell
      if (!ranOn(shell, terminals?.find((terminal) => terminal.id === id))) {
        lose(id)
        continue
      }
      streams.open('pterm:data', id)
      const size = sizes.get(id)
      if (size !== undefined) connection.request('pterm:resize', { id, ...size }).catch(failed('pterm:resize'))
    }
  }

  /** Keeps when each shell opened on this connection started, from the first list that says it. */
  const learnStarts = (terminals: readonly PlainTerminal[]): void => {
    let learnt = false
    for (const { id, startedAtMs } of terminals) {
      const shell = open.get(id)
      if (shell === undefined || shell.startedAtMs !== null || startedAtMs === null) continue
      open.set(id, { ...shell, startedAtMs })
      learnt = true
    }
    if (learnt) keep()
  }

  link.onConnected((connection) => {
    listing?.unsubscribe()
    listSaid = false
    for (const shell of open.values()) {
      streams.close('pterm:data', shell.id)
      unproven.set(shell.id, shell)
    }
    const { device } = connection.welcome
    const heard = (terminals: readonly PlainTerminal[]): void => {
      prove(terminals, connection)
      learnStarts(terminals)
      list({ open: terminals, here: new Set(open.keys()), device: device ?? null })
      listSaid = true
      listHeard()
    }
    listing = connection.subscribe('pterm:list', {
      snapshot: heard,
      event: heard,
      error: (error) => {
        // The next connection's host is asked again.
        if (error instanceof HostConnectionEnded) return
        prove(null, connection)
        list({ open: null })
        listSaid = true
        listHeard()
        deps.log(`host: pterm:list ended (${error.message})`)
      }
    })
    subscription?.unsubscribe()
    subscription = connection.subscribe('pterm:exit', {
      event: ({ id, exitCode }) => {
        if (waiting.some((shell) => shell.id === id)) {
          waiting = waiting.filter((shell) => shell.id !== id)
          keep()
        }
        if (!open.has(id) || unproven.has(id)) return
        drop(id)
        deps.events.tell('pterm:exit', { id, exitCode })
      },
      error: (error) => deps.log(`host: pterm:exit ended (${error.message})`)
    })
    const waiters = hostWaiters
    hostWaiters = []
    for (const resolve of waiters) resolve(connection)
  })

  // A host that went without a stop or a quit leaves its shells running in its
  // session keeper: each keeps its screen, takes no input while there is no
  // stream, and is carried again from the next host's redraw once the window
  // reconnects and that host lists it (`prove`). One it does not is lost.

  /**
   * The host closed a shell's stream. With a reason, it would not carry it: the
   * shell is not there (it went with its keeper), so the window is told it is
   * lost. An ordinary end is `pterm:exit`'s, and a close with the connection
   * waits for the next one.
   */
  const streamClosed = (id: number, reason: string | null, connectionEnded: boolean): void => {
    if (connectionEnded || reason === null || !open.has(id)) return
    lose(id)
  }

  /** A shell the last page had for `path` that the host still has, taken for this ask. */
  const keptFor = async (path: string, separate: boolean): Promise<Shell | undefined> => {
    const match = (): Shell | undefined =>
      waiting.find((shell) => shell.separate === separate && samePath(shell.path, path))
    if (match() === undefined) return undefined
    await heardList()
    waiting = waiting.filter(({ id, startedAtMs }) =>
      listed.open?.some((terminal) => terminal.id === id && terminal.startedAtMs === startedAtMs)
    )
    const kept = match()
    waiting = waiting.filter((shell) => shell !== kept)
    return kept
  }

  /** The one shell this window has open for the folder itself. */
  const ownOf = (path: string): Shell | undefined =>
    [...open.values()].find((shell) => !shell.separate && shell.path === path)

  /** Ends a terminal on its host, or says why it was not. */
  const end = async (id: number): Promise<void> => {
    const connection = deps.current()
    if (connection === null) throw new Error('The terminal was not ended: its host is not connected.')
    try {
      await connection.request('pterm:close', { id })
    } catch (error) {
      failed('pterm:close')(error)
      throw error
    }
  }

  /**
   * Ends the terminal with this number and start, drawn here or not, and lets go of it once its host has. One the
   * host does not list has ended. A null start is one its host does not say, or has not yet of a shell opened here.
   */
  const endNamed = async (id: number, startedAtMs: number | null): Promise<void> => {
    if (deps.current() !== null) {
      await heardList()
      const shell = open.get(id)
      if (shell === undefined || (startedAtMs !== null && shell.startedAtMs !== startedAtMs)) {
        if (listed.open === null) throw new Error('The terminal was not ended: its host does not say which it has.')
        if (!listed.open.some((terminal) => terminal.id === id && terminal.startedAtMs === startedAtMs)) return
      }
    }
    await end(id)
    if (open.has(id)) drop(id)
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
        const connection = await reached(separate)
        const { path, join } = request
        if (join !== undefined) {
          await heardList()
          const there = listed.open?.find(
            (terminal) => terminal.id === join.id && terminal.startedAtMs === join.startedAtMs
          )
          if (there === undefined) throw new Error('That terminal has ended.')
          const { id, shell, startedAtMs } = there
          waiting = waiting.filter((each) => each.id !== id)
          carry({ id, path, shell, separate: true, startedAtMs })
          return { id, shell, requested: null, problem: null }
        }
        if (!separate) {
          if (unproven.size > 0) await heardList()
          const own = ownOf(path)
          if (own !== undefined) return { id: own.id, shell: own.shell, requested: null, problem: null }
        }
        const kept = await keptFor(path, separate)
        if (kept !== undefined) {
          carry(kept)
          return { id: kept.id, shell: kept.shell, requested: null, problem: null }
        }
        // Always one of this window's own: asked for the folder's, a host answers
        // whichever shell is open there, a phone's as well.
        const opened = await connection.request('pterm:open', {
          path,
          cols: request.cols,
          rows: request.rows,
          shell: request.shell ?? null,
          separate: true
        })
        carry({ id: opened.id, path, shell: opened.shell, separate, startedAtMs: null })
        // Its host may have listed it before it answered.
        if (listSaid) learnStarts(listed.open ?? [])
        return opened
      },
      'pterm:close': async ({ id, keep: leave, startedAtMs }) => {
        if (startedAtMs !== undefined) return endNamed(id, startedAtMs)
        const shell = open.get(id)
        if (shell === undefined) return
        const sized = taken.get(id)
        const doubted = unproven.has(id)
        drop(id)
        if (leave === true) {
          // The size asked for here goes back with the panel: nothing here draws it any more.
          if (sized !== undefined && sized === deps.current()) {
            await sized.request('pterm:giveSize', { id }).catch(failed('pterm:giveSize'))
          }
          return
        }
        if (doubted) {
          await heardList()
          if (!ranOn(shell, listed.open?.find((terminal) => terminal.id === id))) return
        }
        await end(id)
      },
      'pterm:shells': async () => (await link.connection()).request('pterm:shells', null),
      'pterm:checkShell': async ({ path }) => (await link.connection()).request('pterm:checkShell', { path })
    },
    sends: {
      'pterm:input': ({ id, data }) => streams.write('pterm:data', id, data),
      'pterm:resize': ({ id, cols, rows }) => {
        if (!open.has(id)) return
        sizes.set(id, { cols, rows })
        if (unproven.has(id)) return
        deps
          .current()
          ?.request('pterm:resize', { id, cols, rows })
          .catch(failed('pterm:resize'))
      },
      'pterm:takeSize': ({ id, cols, rows }) => {
        const connection = deps.current()
        if (connection === null || !open.has(id)) return
        sizes.set(id, { cols, rows })
        if (unproven.has(id)) return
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
