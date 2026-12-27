import {
  agentState,
  closeParentButton,
  closeParentPlan,
  isCommandChild,
  isCrash,
  backendName,
  sessionLabel,
  unlistedOf,
  withListedOf,
  type SessionActivityState,
  type SessionRecord,
  type SessionsOverview,
  type UrgentState
} from '@floti/core/types'
import { launchRequestToHost } from '../../../../shared/host/launch'
import type { HostConnection, HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import {
  activityFromHost,
  endedFromHost,
  historySessionFromHost,
  launchedFromHost,
  launchedProfileFromHost,
  offerFromHost,
  overviewFromHost,
  sessionFromHost
} from '../../../../shared/host/records'
import { createHostResources } from '../../../../shared/host/resources'
import { createTerminalStreams, saysSizeInOrder, type TerminalChannel, type TerminalGrid } from '../../../../shared/host/streams'
import { USED_EVERY_MS, type DesktopBridge, type SessionConfirmRequest, type StartSessionRequest } from '../../../../shared/ipc'
import { createLocalEvents } from './events'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'
import { createTerminalsAdapter, type HostTerminals, type ShellShelf } from './terminals'

/**
 * Sessions and terminals, over the
 * window's own connection: the host owns each session's process, its row and
 * its terminal, and every client sees every session it runs. Which of them
 * have a tab here is this device's own (its saved layout), so the window says
 * (`show`) and the adapter carries only those sessions' terminals, each on a
 * stream of its own. The host starts each new stream with a redraw of the
 * terminal's screen as it is, so a page that has just loaded, or a session
 * opened here from the sessions pane, draws what is there and then streams.
 * A tab closed with the session kept running lets its stream go (`release`).
 *
 * Asked in the window: the question before a running session's tab is closed,
 * after which the host is told to end it without asking again; a question the
 * host asks for another client's close; and main's question before the desktop quits
 * with sessions running, which main sends on `windowSessions:quitConfirm`
 * because it is main that holds the quit.
 *
 * Shown by main: the OS notification for an exit nobody saw. The host judges
 * that from what this window says is on screen, and says nothing is while the
 * window is not in front; the window hands the host's word to main
 * (`windowSessions:notify`), and a click on it comes back as
 * `windowSessions:activate`.
 *
 * Every read goes through `link.connection()`, so a read asked before the
 * window has reached the host waits for the host's answer, and when the host
 * cannot be reached it rejects with the link's sentence, never an empty list.
 *
 * When the host goes without a stop or a quit (it crashed or was killed), its
 * sessions keep running in its session keeper. Each stream ends with the
 * connection, so a tab keeps its last screen and its keys reach nothing, under
 * the host-stopped notice. Once the link has reconnected, the new host's list
 * is the word on each: one still running is carried again on a new stream,
 * which starts with the host's redraw of its screen as it is now. One the
 * list no longer names (it exited or was stopped meanwhile, or went with its
 * keeper) is asked after (`session:endings`) and told on `session:exit` as
 * the host's records say it ended: exited, or lost only when it was. Nothing
 * is resumed here: the host offers back only what it lost, and the window asks
 * for that offer after each reconnect and each session lost at runtime.
 */

/** Whether a host on `protocol` reads `session:focus`'s `active`: from 4.3. */
export const saysWhetherInFront = (protocol: P.ProtocolVersion): boolean =>
  protocol.major > 4 || (protocol.major === 4 && protocol.minor >= 3)

/** Whether a host on `protocol` is told where Floti is used (`client:used`): from 4.21. */
const hearsOfUse = (protocol: P.ProtocolVersion): boolean =>
  protocol.major > 4 || (protocol.major === 4 && protocol.minor >= 21)

/** Whether the window is in front, and word when that changes. */
export interface WindowFront {
  focused(): boolean
  onChange(listener: () => void): void
}

export interface SessionsAdapterDeps {
  link: HostReach
  /** The preload's bridge, for what main keeps: the quit question, notifications, the last run's layout. */
  own: Pick<DesktopBridge, 'invoke' | 'send' | 'on'>
  front: WindowFront
  shelf: ShellShelf | null
  /** What the window calls the host these sessions run on, read when asked; this PC's (`LOCAL_HOST_NAME`) by default. */
  hostName?: () => string
  log?: (line: string) => void
}

type Question = Omit<SessionConfirmRequest, 'id'>

/** The sessions and terminals adapters, and the way in for a session the host started for someone else. */
export type SessionsAdapters = HostAdapter[] & {
  /** A session the host started for a plugin: kept with the window's tabs, its terminal carried. */
  adopt(row: P.SessionRecord): SessionRecord
  /**
   * The sessions this window shows: those with a tab, and the children a
   * parent's tab shows. Each running one not carried yet is carried from here
   * on, on a new stream that starts with its screen, and one the last call named
   * that this does not is let go.
   */
  show(ids: readonly number[]): void
  /** A tab closed with its session kept running: its terminal is no longer carried. */
  release(id: number): void
  /**
   * Calls `listener` with the size a carried session's or plain terminal's
   * terminal has on the host, in order with its output: each time its stream
   * starts, before the redraw that is made for that size, and again wherever
   * it changes. Returns the stop.
   */
  onGrid(listener: (id: number, grid: TerminalGrid, channel: TerminalChannel) => void): () => void
  /** The host's plain terminals now, the same object until they change. */
  terminals(): HostTerminals
  /** Calls `listener` whenever `terminals` changes; returns the stop. */
  onTerminals(listener: () => void): () => void
  /**
   * Watches session `id` on a stream of its own that opens `watch`-only: the
   * host sends its screen as it is and then its live output, and takes no keys
   * and no size from it, so the child is neither typed into nor resized. For a
   * running session this window carries no terminal of, which a peek shows.
   * `size` is told the child's grid before any data, so the screen is drawn at
   * the size it was made at, and again before the screen drawn afresh at
   * another. A host before protocol 4.23 is asked it first (`session:size`),
   * once; for one that cannot say (protocol 2.0) `size` is told null and the
   * stream opens.
   * `closed` is called once when the host or the connection ends the stream;
   * the returned function closes it from here and then says nothing.
   */
  peek(id: number, handlers: PeekHandlers): () => void
  /**
   * What command child `id` last printed, once it has ended
   * (`session:lastLines`, protocol 4.24), the oldest line first. None when it
   * printed nothing, when the host no longer keeps it, and when the host cannot
   * say.
   */
  lastLines(id: number): Promise<readonly string[]>
}

/** What a watch-only stream tells the window. */
export interface PeekHandlers {
  /** The grid the child's terminal has, before the screen drawn at it; null when the host cannot say. */
  size?(grid: { cols: number; rows: number } | null): void
  data(text: string): void
  closed(reason: string | null): void
}

const isRunning = (record: SessionRecord): boolean => record.status === 'running'

/**
 * What closing a running session's tab says it does: it stops the session in
 * its folder and, when it has running children that end with it, how many,
 * leading to the list the question draws under it.
 */
function closeDetail(entry: SessionRecord, ending: number): string {
  const stops = isCommandChild(entry)
    ? `Ending it stops the command running in ${entry.cwd}`
    : `Ending it stops the ${entry.backend === undefined ? 'program' : backendName(entry.backend)} session in ${entry.cwd}`
  if (ending === 1) return `${stops}. It also ends the session it started:`
  if (ending > 1) return `${stops}. It also ends the ${String(ending)} sessions it started:`
  return `${stops}.`
}

/** How the window names this PC's own host in a question; a host on another computer goes by its name. */
export const LOCAL_HOST_NAME = 'this PC’s host'

export function createSessionsAdapters(deps: SessionsAdapterDeps): SessionsAdapters {
  const { link, own } = deps
  const log = deps.log ?? (() => undefined)
  const hostName = deps.hostName ?? (() => LOCAL_HOST_NAME)
  const host = (): Promise<HostConnection> => link.connection()
  /** For what a person starts: fails at once, with a short sentence, while this PC's host cannot be used. */
  const act = forAction(link)

  let current: HostConnection | null = null
  link.onConnected((connection) => {
    current = connection
    void connection.ended.then(() => {
      if (current === connection) current = null
    })
  })

  const events = createLocalEvents(() => {
    void host().catch(() => undefined)
  })
  let shellStreamClosed: (id: number, reason: string | null, connectionEnded: boolean) => void = () => undefined
  const gridListeners = new Set<(id: number, grid: TerminalGrid, channel: TerminalChannel) => void>()
  const streams = createTerminalStreams({
    connection: () => current,
    deliver: (channel, id, data) => events.tell(channel, { id, data }),
    grid: (connection, channel, id) =>
      channel === 'session:data' ? connection.request('session:size', { id }) : null,
    sized: (channel, id, grid) => {
      for (const listener of gridListeners) listener(id, grid, channel)
    },
    closed: (channel, id, reason, connectionEnded) => {
      if (channel === 'pterm:data') shellStreamClosed(id, reason, connectionEnded)
    },
    log
  })
  const resources = createHostResources({
    link: { connection: host, current: () => current, onConnected: (listener) => link.onConnected(listener) },
    emit: (channel, sets) => events.tell(channel, sets),
    log
  })

  /** Every session the host listed or this window started, until it is ended here. */
  const records = new Map<number, SessionRecord>()
  /** The sessions whose tab was closed: an exit that comes after is not theirs to show. */
  const closed = new Set<number>()
  /** The sessions with a tab in this window, whose terminals are carried while they run. */
  const shown = new Set<number>()
  let focused: readonly number[] = []
  let states: SessionActivityState[] = []
  let overview: SessionsOverview = { sessions: [], readAtMs: 0 }
  let subscriptions: HostSubscription[] = []
  /** The connection's first list, which `session:list` waits for. */
  let listed: Promise<void> = Promise.resolve()

  /**
   * Each session's size as its terminal here last asked, kept while there is
   * no connection, and the connection it was last sent on. Every connection is
   * a new client to the host, which attaches it at the session's own size, and
   * a terminal reports its size only when its grid changes; so a size asked
   * for while the window had no host, or before a host restart, reaches the
   * host only when it is sent again on the connection that carries the
   * session's stream.
   */
  const sizes = new Map<number, { cols: number; rows: number }>()
  const sizedOn = new Map<number, HostConnection>()
  const sendSize = (id: number): void => {
    const size = sizes.get(id)
    const connection = current
    if (size === undefined || connection === null || sizedOn.get(id) === connection) return
    sizedOn.set(id, connection)
    connection.request('session:resize', { id, ...size }).catch((error: unknown) => {
      log(`host: session:resize was not taken (${(error as Error).message})`)
    })
  }
  const forgetSize = (id: number): void => {
    sizes.delete(id)
    sizedOn.delete(id)
    taken.delete(id)
  }
  /** The sessions whose size the user took back here from another device, by the connection that asked. */
  const taken = new Map<number, HostConnection>()

  /** Carries a session's terminal while it runs and has a tab here, at the size its terminal asked for. */
  const carry = (record: SessionRecord): void => {
    if (!isRunning(record) || !shown.has(record.id)) return
    streams.open('session:data', record.id)
    sendSize(record.id)
  }

  /** A session started here, which opens in a tab here. */
  const adopt = (record: SessionRecord): SessionRecord => {
    records.set(record.id, record)
    shown.add(record.id)
    carry(record)
    return record
  }

  /** A session that was running here has ended: the window hears it as it would the host's `session:exit`. */
  const ended = (record: SessionRecord): void => {
    records.set(record.id, record)
    streams.close('session:data', record.id)
    forgetSize(record.id)
    events.tell('session:exit', record)
  }

  /**
   * Adopts what the host lists. A session running here that the host lists
   * ended is told as ended. Answers the sessions held here as running that
   * the list does not name at all, which a connection's first list asks the
   * host after (`settle`): the host lists only running sessions and kept
   * children, so one missing from it may have exited, been stopped or been
   * lost while the window had no host.
   */
  const adoptAll = (rows: readonly P.SessionRecord[]): SessionRecord[] => {
    const listed = new Set<number>()
    for (const row of rows) {
      const record = sessionFromHost(row)
      listed.add(record.id)
      const known = records.get(record.id)
      if (known !== undefined && isRunning(known) && !isRunning(record)) {
        ended(record)
        continue
      }
      if (known === undefined || known.status !== record.status) {
        // A rename answered here at once keeps its label until the host's row follows.
        records.set(record.id, record)
      } else {
        // What a child last told its parent and what a session's agent says it is doing come
        // and go with its turns, so they are taken from every listing; the rest of a known
        // row stays as the window has it.
        records.set(record.id, withListedOf(known, record))
      }
      carry(records.get(record.id)!)
    }
    // The host lists every stopped child it keeps under a running parent, so one held here
    // as kept that it no longer lists was removed, resumed as a new row, or lost its parent.
    for (const [id, record] of records) {
      if (!listed.has(id)) records.set(id, unlistedOf(record))
    }
    return [...records.values()].filter((record) => isRunning(record) && !listed.has(record.id))
  }

  /**
   * Tells how each of `gone`, held here as running and not named by a new
   * connection's first list, ended, by the host's records: exited (by itself
   * or stopped) as the row says, lost only when the row says lost or the host
   * holds no row for it. A host before protocol 4.1 cannot say, and every one
   * reads as lost, as it did. One the host says still runs is left for the
   * next list, and one told ended meanwhile is not told again.
   */
  const settle = async (connection: HostConnection, gone: readonly SessionRecord[]): Promise<void> => {
    if (gone.length === 0) return
    let byId = new Map<number, P.SessionEnding>()
    try {
      const endings = await connection.request('session:endings', { ids: gone.map((record) => record.id) })
      byId = new Map(endings.map((ending) => [ending.id, ending]))
    } catch (error) {
      log(`host: session:endings failed (${(error as Error).message}); the sessions it named read as lost`)
    }
    for (const { id } of gone) {
      const known = records.get(id)
      if (known === undefined || !isRunning(known)) continue
      const ending = byId.get(id)
      if (ending?.status === 'running') continue
      ended(
        ending === undefined || ending.status === 'lost'
          ? { ...known, status: 'lost', exitCode: null }
          : endedFromHost(known, ending)
      )
    }
  }

  /** A session's state as the close question dots it: what the host last said it was doing. */
  const stateOf = (session: SessionRecord): UrgentState => {
    if (!isRunning(session)) return isCrash(session) ? 'failed' : 'ended'
    return agentState(states.find((state) => state.id === session.id)?.activity)
  }

  const sendFocus = (): void => {
    const connection = current
    if (connection === null) return
    const active = deps.front.focused()
    // A host from protocol 4.3 is told what is on screen and whether the
    // window is in front, and judges by both: whom an exit is worth a
    // notification for, and which window a session's desktop tools open in.
    // One before it is told a window that is not in front shows nothing,
    // because nobody is watching it.
    const saysFront = saysWhetherInFront(connection.welcome.protocol)
    const ids = saysFront || active ? [...focused] : []
    connection.request('session:focus', saysFront ? { ids, active } : { ids }).catch((error: unknown) => {
      log(`host: session:focus was not taken (${(error as Error).message})`)
    })
  }
  deps.front.onChange(sendFocus)

  // Whether its user's phones are told of sessions turns on where Floti was last used.
  // A host that is not connected then is told as it connects, while that is still so.
  let untold: number | null = null
  const tellUse = (): void => {
    const connection = current
    const at = untold
    if (connection === null || at === null || !hearsOfUse(connection.welcome.protocol)) return
    if (Math.abs(Date.now() - at) >= USED_EVERY_MS) return
    connection.request('client:used', null).then(
      () => {
        if (untold === at) untold = null
      },
      (error: unknown) => log(`host: client:used was not taken (${(error as Error).message})`)
    )
  }
  own.on('window:used', () => {
    untold = Date.now()
    tellUse()
  })
  link.onConnected(tellUse)

  // Questions asked in the window, each answered once, by the id it was asked
  // with. `keep` is the quit question's Quit and keep sessions running.
  const questions = new Map<number, (agreed: boolean, keep: boolean) => void>()
  let nextQuestion = 1
  const ask = (question: Question, answered: (agreed: boolean, keep: boolean) => void): void => {
    if (events.count('session:confirm') === 0) {
      // Nobody to ask: what is running stays running.
      log(`host: nothing in the window could ask “${question.message}”`)
      answered(false, false)
      return
    }
    const id = nextQuestion++
    questions.set(id, answered)
    events.tell('session:confirm', { id, ...question })
  }
  const asking = (question: Question): Promise<boolean> =>
    new Promise((resolve) => ask(question, (agreed) => resolve(agreed)))

  let relisting: Promise<void> | null = null
  let relistAgain = false
  /**
   * Adopts what the host lists now: a session started elsewhere, such as one a
   * plugin asked for or a parent's agent tool. Settles once a list asked for
   * after this call has been adopted, whoever else was already asking.
   */
  function relist(): Promise<void> {
    if (relisting !== null) {
      relistAgain = true
      return relisting
    }
    let finished: () => void = () => undefined
    const settled = new Promise<void>((resolve) => {
      finished = resolve
    })
    relisting = settled
    void (async (): Promise<void> => {
      try {
        do {
          relistAgain = false
          const connection = current
          if (connection === null) return
          adoptAll(await connection.request('session:list', null))
        } while (relistAgain)
      } catch (error) {
        log(`host: session:list failed (${(error as Error).message})`)
      } finally {
        relisting = null
        finished()
      }
    })()
    return settled
  }

  const onExit = (row: P.SessionRecord): void => {
    const record = sessionFromHost(row)
    streams.close('session:data', record.id)
    forgetSize(record.id)
    // A session whose tab was closed has nobody to tell. A command a session started that
    // ended before the window was told of it is the one exit nobody was told of (the host
    // lists running sessions only), and it is kept like any other, to show how it ended.
    if (!records.has(record.id) && (!isCommandChild(record) || closed.has(record.id))) return
    records.set(record.id, record)
    events.tell('session:exit', record)
  }

  link.onConnected((connection) => {
    for (const subscription of subscriptions) subscription.unsubscribe()
    // Every terminal is carried afresh on this connection: the host starts each
    // new stream with a redraw of the screen as it is.
    for (const record of records.values()) streams.close('session:data', record.id)
    const failed = (channel: string) => (error: Error) => log(`host: ${channel} ended (${error.message})`)
    // Listed again before the window is told, so that a window which asks for the
    // list because of what it is told is answered by the list taken for it.
    const setStates = (next: readonly P.SessionActivityState[], moved: boolean): void => {
      states = activityFromHost(next)
      // A window hearing of a session it does not know asks for the list at
      // once, so what the host lists is adopted before the word goes out.
      if (moved) void relist().then(() => events.tell('session:activity', states))
      else events.tell('session:activity', states)
    }
    const setOverview = (next: P.SessionsOverview, moved: boolean): void => {
      overview = overviewFromHost(next)
      if (moved) void relist()
      events.tell('sessions:overview', overview)
    }
    subscriptions = [
      connection.subscribe('session:exit', { event: onExit, error: failed('session:exit') }),
      connection.subscribe('session:notify', {
        event: (row) => {
          const record = sessionFromHost(row)
          if (shown.has(record.id)) own.send('windowSessions:notify', record)
        },
        error: failed('session:notify')
      }),
      connection.subscribe('session:activate', {
        event: ({ id }) => events.tell('session:activate', { id }),
        error: failed('session:activate')
      }),
      connection.subscribe('session:confirm', {
        // Another client closed a session without asking first: asked here too.
        event: ({ id, ...question }) =>
          ask(question, (agreed) => {
            connection.request('session:confirmed', { id, agreed }).catch((error: unknown) => {
              log(`host: session:confirmed was not taken (${(error as Error).message})`)
            })
          }),
        error: failed('session:confirm')
      }),
      connection.subscribe('session:activity', {
        snapshot: (next) => setStates(next, false),
        event: (next) => setStates(next, true),
        error: failed('session:activity')
      }),
      connection.subscribe('sessions:overview', {
        snapshot: (next) => setOverview(next, false),
        event: (next) => setOverview(next, true),
        error: failed('sessions:overview')
      })
    ]
    listed = connection.request('session:list', null).then(
      async (rows) => {
        await settle(connection, adoptAll(rows))
        sendFocus()
      },
      (error: unknown) => log(`host: session:list failed (${(error as Error).message})`)
    )
  })

  /**
   * A session with no profile and nothing composed, on the agent CLI the
   * host's order picks for a launch that names none.
   */
  async function startPlain(req: StartSessionRequest): Promise<SessionRecord> {
    const row = await (
      await act()
    ).request('session:start', {
      cwd: req.cwd,
      projectPath: req.projectPath ?? null,
      name: req.name ?? null,
      backend: null,
      profileId: null,
      overlays: null,
      extraFolders: null,
      model: null,
      effort: null,
      agent: null,
      permissionMode: null,
      openingPrompt: null,
      cols: req.cols,
      rows: req.rows
    })
    return adopt(sessionFromHost(row))
  }

  // Main's question before it quits, and a click on a notification, both
  // heard once the window listens for questions and activations.
  let quitHeard = false
  const confirmRoute = events.listen('session:confirm')
  let activateHeard = false
  const activateRoute = events.listen('session:activate')

  const sessions: HostAdapter = {
    requests: {
      'session:start': startPlain,
      'session:launch': async (req) => {
        const launched = launchedFromHost(
          await (
            await act()
          ).request('session:launch', launchRequestToHost(req))
        )
        adopt(launched.session)
        return launched
      },
      'profile:launch': async (req) => {
        const launched = launchedProfileFromHost(
          await (await act()).request('profile:launch', { profileId: req.profileId, cols: req.cols, rows: req.rows })
        )
        adopt(launched.session)
        return launched
      },
      'history:resume': async (req) => {
        const resumed = await (
          await act()
        ).request('history:resume', {
          sessionId: req.sessionId,
          ...(req.agent == null ? {} : { agent: req.agent }),
          ...(req.session === undefined ? {} : { session: req.session }),
          cols: req.cols,
          rows: req.rows
        })
        const session = adopt(sessionFromHost(resumed.session))
        return {
          session,
          history: historySessionFromHost(resumed.history),
          ...(resumed.alreadyRunning === true ? { alreadyRunning: true } : {}),
          ...(resumed.warnings === undefined ? {} : { warnings: resumed.warnings })
        }
      },
      'session:restorable': async () => {
        // A host that cannot be reached could not say what it holds: that is
        // could not read, never nothing to offer, so an offer already shown stays.
        const offer = await (await host()).request('session:restorable', null)
        if (offer === null) return null
        return offerFromHost(offer, await own.invoke('windowSessions:lostLayout'))
      },
      'session:restore': async (req) => {
        const result = await (await act()).request('session:restore', { sessions: req.sessions })
        const restored = result.restored.map(({ from, launched }) => {
          const mapped = launchedFromHost(launched)
          adopt(mapped.session)
          return { from, launched: mapped }
        })
        const running = (result.running ?? []).map(({ from, session }) => ({
          from,
          session: adopt(sessionFromHost(session))
        }))
        return { restored, failed: result.failed, ...(running.length === 0 ? {} : { running }) }
      },
      'session:close': async (req) => {
        const entry = records.get(req.id)
        if (entry === undefined) return { closed: true }
        if (isRunning(entry) && req.force !== true) {
          // The host is named by the window: a client names its hosts.
          // A parent's children end with it unless they were started to outlive it.
          const plan = closeParentPlan([...records.values()], entry.id, stateOf)
          const agreed = await asking({
            kind: 'close-session',
            message: `“${sessionLabel(entry)}” is still running on ${hostName()}.`,
            detail: closeDetail(entry, plan.ends.length),
            folder: entry.cwd,
            confirmLabel: closeParentButton(plan.ends.length),
            sessionNames: [sessionLabel(entry), ...plan.ends.map(({ child }) => sessionLabel(child))],
            ...(plan.ends.length === 0 && plan.outlives.length === 0
              ? {}
              : {
                  endingIds: plan.ends.map(({ child }) => child.id),
                  outlivingIds: plan.outlives.map(({ child }) => child.id)
                })
          })
          if (!agreed) return { closed: false }
        }
        const now = records.get(req.id)
        if (now === undefined) return { closed: true }
        // Asked already, so the host is told not to ask again.
        if (isRunning(now)) await (await act()).request('session:close', { id: req.id, force: true })
        // Ended, and still on screen where it was ended: its row follows on
        // `session:exit`, and the window forgets it when it is closed there.
        if (req.keep === true) return { closed: true }
        records.delete(req.id)
        closed.add(req.id)
        shown.delete(req.id)
        streams.close('session:data', req.id)
        forgetSize(req.id)
        if (focused.includes(req.id)) {
          focused = focused.filter((id) => id !== req.id)
          sendFocus()
        }
        return { closed: true }
      },
      'session:list': async () => {
        await host()
        await listed
        return [...records.values()]
      },
      'session:activity': async () => {
        await host()
        return states
      },
      'sessions:overview': async () => {
        await host()
        return overview
      },
      'sessions:resources': () => resources.snapshots(),
      'session:openBackground': async (req) => {
        const row = await (
          await act()
        ).request('session:openBackground', {
          backend: req.backend,
          jobId: req.jobId,
          cols: req.cols,
          rows: req.rows
        })
        return adopt(sessionFromHost(row))
      },
      'session:stopBackground': async (req) => {
        await (await act()).request('session:stopBackground', { backend: req.backend, jobId: req.jobId })
      },
      'session:enqueue': async ({ id, text }) => {
        await (await act()).request('session:enqueue', { hostSessionId: id, text })
      },
      'session:setNotify': async (req) => {
        const row = await (await act()).request('session:setNotify', { session: req.session, level: req.level })
        const record = sessionFromHost(row)
        if (records.has(record.id)) records.set(record.id, record)
        return record
      },
      'session:rename': async (req) => {
        const entry = records.get(req.id)
        if (entry === undefined) throw new Error('That session is not running.')
        const trimmed = req.label?.trim()
        const label = trimmed === undefined || trimmed === '' ? null : trimmed
        // Answered at once, as the desktop's own rename is; the host's row follows.
        const renamed: SessionRecord = { ...entry, label }
        records.set(req.id, renamed)
        void act()
          .then((connection) => connection.request('session:rename', { id: req.id, label }))
          .then(
            (row) => {
              if (records.has(row.id)) records.set(row.id, sessionFromHost(row))
            },
            (error: unknown) => log(`host: session:rename failed (${(error as Error).message})`)
          )
        return renamed
      }
    },
    sends: {
      'session:input': ({ id, data }) => streams.write('session:data', id, data),
      'session:resize': ({ id, cols, rows }) => {
        if (!records.has(id)) return
        sizes.set(id, { cols, rows })
        sizedOn.delete(id)
        sendSize(id)
      },
      'session:takeSize': ({ id, cols, rows }) => {
        const connection = current
        if (connection === null || !records.has(id)) return
        sizes.set(id, { cols, rows })
        taken.set(id, connection)
        connection.request('session:takeSize', { hostSessionId: id, cols, rows }).catch((error: unknown) => {
          log(`host: session:takeSize was not taken (${(error as Error).message})`)
        })
      },
      'session:focus': ({ ids }) => {
        focused = [...ids]
        sendFocus()
      },
      'session:confirmed': ({ id, agreed, keep }) => {
        const answered = questions.get(id)
        questions.delete(id)
        answered?.(agreed, keep === true)
      },
      'sessions:watch': ({ watching }) => resources.watch(watching)
    },
    events: {
      'session:data': events.listen('session:data'),
      'session:exit': events.listen('session:exit'),
      'session:activity': events.listen('session:activity'),
      'sessions:overview': events.listen('sessions:overview'),
      'sessions:resources': events.listen('sessions:resources'),
      'session:confirm': (listener) => {
        if (!quitHeard) {
          quitHeard = true
          own.on('windowSessions:quitConfirm', ({ id, ...question }) =>
            ask(question, (agreed, keep) =>
              own.send('windowSessions:quitConfirmed', { id, answer: agreed ? 'end' : keep ? 'keep' : 'cancel' })
            )
          )
        }
        return confirmRoute(listener)
      },
      'session:activate': (listener) => {
        if (!activateHeard) {
          activateHeard = true
          own.on('windowSessions:activate', (payload) => events.tell('session:activate', payload))
        }
        return activateRoute(listener)
      }
    }
  }

  const terminals = createTerminalsAdapter({
    link,
    current: () => current,
    streams,
    events,
    shelf: deps.shelf,
    log
  })
  shellStreamClosed = terminals.streamClosed

  /** A session no longer shown here: its terminal is no longer carried. */
  const release = (id: number): void => {
    shown.delete(id)
    streams.close('session:data', id)
    // The size asked for here goes back with the tab: nothing here draws it any more.
    if (taken.get(id) === current && current !== null) {
      current.request('session:giveSize', { hostSessionId: id }).catch((error: unknown) => {
        log(`host: session:giveSize was not taken (${(error as Error).message})`)
      })
    }
    taken.delete(id)
    if (focused.includes(id)) {
      focused = focused.filter((each) => each !== id)
      sendFocus()
    }
  }
  /** What the last `show` named, so the next lets go of whatever it no longer names. */
  let named = new Set<number>()

  return Object.assign([sessions, terminals], {
    adopt: (row: P.SessionRecord) => adopt(sessionFromHost(row)),
    show: (ids: readonly number[]) => {
      const next = new Set(ids)
      // A child its parent's tab stopped showing (the pane lost its room, the
      // setting went off, the parent's tab closed) is no longer carried.
      for (const id of named) if (!next.has(id)) release(id)
      named = next
      for (const id of ids) {
        shown.add(id)
        const record = records.get(id)
        if (record !== undefined) carry(record)
      }
    },
    release,
    terminals: terminals.terminals,
    onTerminals: terminals.onTerminals,
    onGrid: (listener: (id: number, grid: TerminalGrid, channel: TerminalChannel) => void) => {
      gridListeners.add(listener)
      return () => gridListeners.delete(listener)
    },
    lastLines: (id: number) =>
      host()
        .then((connection) => connection.request('session:lastLines', { hostSessionId: id }))
        .then(
          ({ lines }) => lines,
          () => []
        ),
    peek: (id: number, handlers: PeekHandlers) => {
      const connection = current
      if (connection === null) {
        queueMicrotask(() => handlers.closed(`${hostName()} is not connected.`))
        return () => undefined
      }
      const follows = saysSizeInOrder(connection.welcome.protocol)
      let open = true
      let stream: { close(): void } | null = null
      const begin = (): void => {
        if (!open) return
        const decoder = new TextDecoder('utf-8')
        let drawn: TerminalGrid | null = null
        const mine = connection.openStream(
          'session:data',
          follows ? { id, watch: true, follow: {} } : { id, watch: true },
          {
            state: ({ cols, rows, fill }) => {
              if (!open || stream !== mine) return
              if (drawn?.cols === cols && drawn.rows === rows) return
              if (fill === undefined && drawn !== null) {
                // The child has another size: its screen is asked for afresh, drawn at it.
                mine.close()
                begin()
                return
              }
              drawn = { cols, rows }
              handlers.size?.({ cols, rows })
            },
            data: (bytes) => {
              if (!open || stream !== mine) return
              const text = decoder.decode(bytes, { stream: true })
              if (text !== '') handlers.data(text)
            },
            close: (reason) => {
              if (!open || stream !== mine) return
              open = false
              const rest = decoder.decode()
              if (rest !== '') handlers.data(rest)
              handlers.closed(reason)
            }
          }
        )
        stream = mine
      }
      if (follows) {
        begin()
        return () => {
          if (!open) return
          open = false
          stream?.close()
        }
      }
      // The grid first, so the screen the stream starts with is drawn at its
      // own size. A host that cannot say, or a session that has gone, opens the
      // stream all the same: it answers for the session itself.
      void connection.request('session:size', { id }).then(
        (grid) => {
          if (open) handlers.size?.({ cols: grid.cols, rows: grid.rows })
          begin()
        },
        () => {
          if (open) handlers.size?.(null)
          begin()
        }
      )
      return () => {
        if (!open) return
        open = false
        stream?.close()
      }
    }
  })
}
