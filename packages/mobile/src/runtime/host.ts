import type {
  LiveSession,
  NotifyLevel,
  PlainTerminal,
  RouteAddress,
  RouteState,
  SessionActivityState,
  SessionRecord,
  SessionsOverview,
  TimingNetwork
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Channels, type ChatLoad } from './channels'
import { Connector, type Phone } from './connection'
import { type ChatsOpened, Openings } from './openings'
import type { KnownHost, Link, Ports, SavedHost } from './ports'
import { sameDoor, samePlace } from './place'
import { waitAfter } from './retries'
import { clockAhead, crashOf, isUsersCrash, namesIn, sessionsOf } from './sessions'
import { chatLine, inFull, type StepTimes, type Tried } from './steps'
import { Cell } from './store'
import { PanelList } from './panels'
import { TerminalList } from './terminals'
import { connectionTiming, takesTimings, Timings } from './timings'
import {
  type ChannelListener,
  type EventChannel,
  type Host,
  type HostCode,
  type HostFacts,
  type HostRuntime,
  type HostPanels,
  type HostSession,
  type HostSessions,
  type HostState,
  type HostTerminals,
  type KeyFailure,
  type KeyOf,
  RequestFailed,
  type RequestChannel,
  type RequestOf,
  type Resumable,
  type Resumed,
  type ResponseOf,
  type Store,
  type Stream,
  type StreamChannel,
  type StreamListener,
  type StreamParamsOf,
  type Subscription,
  type TerminalId,
  type TerminalListener,
  type TerminalStream
} from './types'

/** How long a connection may say nothing before it has given what the list is made of. One whose path died is so made again within 10 s. */
const FIRST_ANSWERS = 9_000
/** It doubles for each connection in a row it ended, as the way there may only be slow. After this many it is not limited. */
const MOST_CUT = 3

/** How long a host that is being removed has to hear that the phone is gone. */
const FAREWELL = 2_000

const NO_SESSIONS: HostSessions = { list: [], asOf: null }

/** How many conversations are looked through for one, the latest first. */
const HISTORY = 200

/** How many dismissed crashes are remembered, more than a host lists. */
const DISMISSED = 100

/** Whether `session` is in the conversation `id`. */
const isSameTalk = ({ conversationId }: HostSession, id: string | null | undefined) =>
  id !== null && id !== undefined && conversationId === id

/** One host, connected and followed while the app is open. */
export class OneHost implements HostRuntime {
  readonly id: string
  readonly host: Cell<Host>
  readonly facts: Cell<HostFacts | null>
  readonly sessions: Cell<HostSessions>
  readonly tried = new Cell<Tried | null>(null)
  readonly chat = new Cell<ChatLoad | null>(null)
  readonly route = new Cell<RouteState | null>(null)
  readonly #terminals = new TerminalList()
  readonly #panels = new PanelList()
  readonly #ports: Ports
  readonly #channels: Channels
  readonly #openings: Openings
  readonly #timings: Timings
  /** Whether the host takes timings, as it last said its version. */
  #takesTimings = false
  #network: TimingNetwork
  /** How many requests of the app's have no answer yet. */
  #unanswered = 0
  readonly #connector: Connector
  #known: KnownHost | null
  /** Lets the phone in the first time, and goes with each attempt until it is in. */
  #code: HostCode | null
  /** What the host said, each null until it has, on this connection. */
  #records: SessionRecord[] | null = null
  #activity: SessionActivityState[] | null = null
  #live: LiveSession[] | null = null
  /** Those that crashed, until they are resumed or dismissed. */
  #crashed: readonly HostSession[]
  /** Those of them the user put away here, which the host still says. */
  #dismissed: readonly number[]
  /** The host is to say which crashed: on each connection, and after a gap in what it told. */
  #asksCrashed = true
  /** The host is too old to say it. */
  #isOlder = false
  /** Those that ended since the last list was asked for, which may still have them. */
  readonly #ended = new Set<number>()
  /** What is shown is another computer's, whose sessions this one knows nothing of. */
  #isElsewhere = false
  #ahead = 0
  /** The connection whose first answers have not all come. */
  #opening: { link: Link; steps: StepTimes; since: number; listed: number | null } | null = null
  #callOffLimit = () => {}
  /** How many connections in a row were ended for being silent too long. */
  #cut = 0
  #inFront: boolean
  /** The user came to the app, and the host has not heard of it. */
  #used: boolean
  /** A list is being asked for, and whether another is wanted after it. */
  #listing: 'no' | 'once' | 'again' = 'no'
  /** The last list asked for on this connection was given, and how many in a row were not. */
  #listed = false
  /** The notifications were held against the list, on this connection and since the app came to the front. */
  #stood = false
  #failures = 0
  #callOffList = () => {}
  #followed: Subscription[] = []
  /** What the cache holds, as it was written. */
  #cached: string | null = null
  #stopped = false
  /** What the host was told of notifications last: one after another, so the newest is told last. */
  #registering: Promise<unknown> = Promise.resolve()

  constructor(
    ports: Ports,
    saved: SavedHost,
    sessions: HostSessions | null,
    phone: Phone,
    private readonly owner: {
      readonly isTrial: () => boolean
      readonly learned: (saved: SavedHost) => void
      /** What to call a host by the name its computer gives, where it gives one. */
      readonly nameFor: (computer: string | undefined) => string
    },
    code: HostCode | null = null
  ) {
    this.#ports = ports
    this.#network = phone.network.kind
    const now = () => ports.clock.now()
    this.#openings = new Openings(ports.clock, () => this.#network, (timing) => {
      if (timing) this.#timings.add({ kind: 'opening', ...timing })
      this.#timings.advance()
    })
    const loaded = (load: ChatLoad) => {
      this.chat.set(load)
      ports.note(chatLine(load))
    }
    this.#channels = new Channels(now, loaded, this.#openings, () => this.#timings.advance())
    this.#timings = new Timings(now, () => this.#channels.isQuiet() && !this.#openings.waits && this.#unanswered === 0)
    this.id = saved.host.id
    this.#inFront = phone.inFront
    this.#used = phone.inFront
    this.host = new Cell(saved.host)
    this.#known = saved.known
    this.#code = code
    this.facts = new Cell(saved.known?.facts ?? null)
    this.sessions = new Cell(sessions ?? NO_SESSIONS)
    this.#crashed = sessions?.crashed ?? []
    this.#dismissed = sessions?.dismissed ?? []
    this.#connector = new Connector({
      clock: ports.clock,
      dial: ports.dial,
      addKey: ports.addKey,
      phone,
      target: () => ({ host: this.host.get(), known: this.#known, code: this.#code }),
      trial: owner.isTrial,
      learned: (known, welcome) => {
        // The user did not name it. From here on its name is theirs to change.
        if (this.#code && !this.#known) this.host.set({ ...this.host.get(), name: owner.nameFor(welcome.computer) })
        this.#code = null
        this.#takesTimings = takesTimings(welcome)
        // The host says its address anew on each connection, which may end first.
        const facts = { ...known.facts, backends: welcome.backends.map(({ id, name }) => ({ id, name })) }
        this.#known = { ...known, facts, route: this.#known?.route ?? null }
        this.facts.set(facts)
        this.owner.learned(this.saved)
      },
      failed: (link) => this.#say({ connected: false, times: link.steps() }, link),
      carry: (link) => {
        this.#cutShort()
        this.#forget()
        // Followed afresh on each connection: a channel that was refused, or
        // whose listener threw, is not carried to the next.
        for (const each of this.#followed) each.unsubscribe()
        this.#followed = []
        this.#channels.carryOver(link)
        this.#timings.carryOver(link, this.#takesTimings)
        if (!link) return this.#save()
        this.#opening = { link, steps: link.steps(), since: ports.clock.now(), listed: null }
        this.#limit()
        this.#list()
        this.#followSessions()
        this.#channels.listing()
        this.#followTerminals()
        this.#followPanels()
        this.#followRoute()
        this.register()
        this.#sayUsed()
      }
    })
  }

  get state(): Store<HostState> {
    return this.#connector.state
  }

  get opened(): ChatsOpened {
    return this.#openings
  }

  get terminals(): Store<HostTerminals> {
    return this.#terminals.shown
  }

  get panels(): Store<HostPanels> {
    return this.#panels.shown
  }

  get saved(): SavedHost {
    return { host: this.host.get(), known: this.#known }
  }

  start(): void {
    this.#connector.start()
  }

  retry(): void {
    this.#connector.retry()
  }

  letIn(password: string): Promise<KeyFailure | null> {
    return this.#connector.letIn(password)
  }

  phoneChanged(phone: Phone): void {
    if (phone.inFront !== this.#inFront) this.#used = phone.inFront
    this.#inFront = phone.inFront
    this.#network = phone.network.kind
    if (!phone.inFront) this.#openings.away()
    this.#keepWay()
    this.#connector.phoneChanged(phone)
    this.#limit()
    this.#sayUsed()
    // The app may be ended while it is behind, without being told.
    if (!phone.inFront) this.#save()
  }

  change(host: Host): void {
    const before = this.host.get()
    this.host.set(host)
    if (samePlace(before, host)) return
    // It may be another computer's by now, and this would lead to the old one.
    if (this.#known) this.#known = { ...this.#known, route: null, way: undefined }
    this.#connector.startOver()
    this.#isElsewhere = true
    this.#crashed = []
    this.#dismissed = []
    // Another computer's screens are not this one's.
    this.#terminals.startOver()
    this.#panels.startOver()
    this.#ports.letGoTerminals(this.id)
    this.#letGoDoor(before)
  }

  /** Connects anew with another code. It is kept once the host has let the phone in. */
  renew(code: HostCode): void {
    const before = this.host.get()
    this.host.set({ id: before.id, name: before.name, door: code.door })
    this.#letGoDoor(before)
    this.#code = code
    this.#connector.startOver()
    this.#terminals.startOver()
    this.#panels.startOver()
    this.#ports.letGoTerminals(this.id)
  }

  /** Ends it for good, and writes nothing more of it. */
  stop(): void {
    this.#stopped = true
    this.#callOffList()
    this.#callOffLimit()
    this.#opening = null
    this.#connector.stop()
    this.#ports.letGoTerminals(this.id)
    this.#letGoDoor(this.host.get())
  }

  /** What led to the door that `host` had is of no use any more. */
  #letGoDoor(host: Host): void {
    if (host.door) this.#ports.letGoDoor(host.door.endpoint)
  }

  /**
   * Tells the host where to send notifications, or to send none. It is told on
   * each connection: it forgets a phone that does not come back, and may have
   * been away when the switch went off.
   */
  register(): void {
    const { push } = this.#ports
    const { link } = this.#connector
    if (!push || !link) return
    this.#registering = this.#registering
      .then(() => push.registration())
      .then((registration) => {
        if (this.#connector.link !== link) return
        const told = registration ? link.request('push:register', registration) : link.request('push:unregister', null)
        told.catch((error: unknown) => {
          // An older host has no such channel, and one that went away is told the next time.
          if (error instanceof RequestFailed && (error.kind === 'offline' || error.code === 'unknownChannel')) return
          this.#ports.log('registering for notifications', error)
        })
      })
      .catch((error: unknown) => this.#ports.log('reading the registration', error))
  }

  /**
   * Says once, each time the app comes to the front, that the user is at this
   * phone: a host tells phones of its sessions only while they are.
   */
  #sayUsed(): void {
    const { link } = this.#connector
    if (!this.#ports.push || !link || !this.#used) return
    this.#used = false
    const said = link.request('client:used', null).then(() => {
      if (this.#connector.link !== link) return
      // What the host told while the app was behind came before this, so the list
      // is as it is now. Not every phone hears of all that is over.
      this.#stood = false
      this.#publish()
    })
    said.catch((error: unknown) => {
      if (error instanceof RequestFailed && error.kind === 'offline') {
        // The next connection says it, unless the user left meanwhile. It may
        // be there already, as one that is dead is found out late.
        this.#used = this.#inFront
        if (this.#connector.link !== link) this.#sayUsed()
        return
      }
      // An older host tells them wherever the user is.
      if (!(error instanceof RequestFailed && error.code === 'unknownChannel')) this.#ports.log('saying that the app is used', error)
    })
  }

  /** Has the host send this phone nothing more, as it is being removed. It is not waited for long. */
  async unregister(): Promise<void> {
    const { link } = this.#connector
    if (!this.#ports.push || !link) return
    await new Promise<void>((done) => {
      const callOff = this.#ports.clock.after(FAREWELL, done)
      const told = () => {
        callOff()
        done()
      }
      link.request('push:unregister', null).then(told, told)
    })
  }

  async request<C extends RequestChannel>(channel: C, payload: RequestOf<C>): Promise<ResponseOf<C>> {
    const { link } = this.#connector
    if (!link) throw new RequestFailed('offline', null, 'the host is not connected')
    this.#unanswered += 1
    try {
      return (await link.request(channel, payload)) as ResponseOf<C>
    } finally {
      this.#unanswered -= 1
      this.#timings.advance()
    }
  }

  show(sessionId: number): () => void {
    return this.#channels.show(sessionId)
  }

  ahead(): number {
    return this.#ahead
  }

  relayed(): boolean {
    return this.#connector.link?.relayed() ?? false
  }

  rename(sessionId: number, name: string): Promise<void> {
    // Its children name it too, which the list then says.
    return this.#change('session:rename', { id: sessionId, label: name.trim() || null })
  }

  setNotify(sessionId: number, level: NotifyLevel | null): Promise<void> {
    return this.#change('session:setNotify', { session: sessionId, level })
  }

  async resume({ sessionId, conversationId, agent }: Resumable, grid: { cols: number; rows: number }): Promise<Resumed> {
    const { link } = this.#connector
    // A host before 4.28 reads the conversation and its agent, and not the session.
    const as = agent === undefined ? await this.#agentOf(conversationId) : agent
    const { session, warnings = [] } = await this.request('history:resume', {
      sessionId: conversationId,
      ...(sessionId !== null && { session: sessionId }),
      ...(as !== null && { agent: as }),
      ...grid
    })
    this.#crashed = this.#crashed.filter(({ id }) => id !== sessionId)
    if (this.#connector.link === link && this.#records) {
      this.#records = [...this.#records.filter(({ id }) => id !== session.id), session]
      this.#list()
    }
    this.#publish()
    return { id: session.id, warnings }
  }

  /** The agent a conversation was started as, by the host's history. */
  async #agentOf(conversationId: string): Promise<string | null> {
    const { sessions } = await this.request('history:sessions', {
      search: null,
      scope: null,
      project: null,
      resumableOnly: null,
      limit: HISTORY
    })
    return sessions.find(({ sessionId }) => sessionId === conversationId)?.agent ?? null
  }

  dismiss(sessionId: number): void {
    this.#dismissed = [...this.#dismissed.filter((id) => id !== sessionId), sessionId].slice(-DISMISSED)
    this.#crashed = this.#crashed.filter(({ id }) => id !== sessionId)
    this.#show(this.sessions.get())
  }

  holdTerminal(terminal: PlainTerminal): () => void {
    return this.#terminals.hold(terminal)
  }

  async closeTerminal(terminal: PlainTerminal): Promise<void> {
    await this.request('pterm:close', { id: terminal.id })
    this.#terminals.closed(terminal)
  }

  /** Changes a session, which shows at once, and lists them again. */
  async #change<C extends 'session:rename' | 'session:setNotify'>(channel: C, change: RequestOf<C>): Promise<void> {
    const { link } = this.#connector
    const changed: SessionRecord = await this.request(channel, change)
    if (this.#connector.link !== link || !this.#records) return
    this.#records = this.#records.map((record) => (record.id === changed.id ? changed : record))
    this.#publish()
    this.#list()
  }

  subscribe<C extends EventChannel>(channel: C, key: KeyOf<C>, listener: ChannelListener<C>): Subscription {
    return this.#channels.follow(channel, key, listener as ChannelListener<EventChannel>)
  }

  openStream<C extends StreamChannel>(channel: C, params: StreamParamsOf<C>, listener: StreamListener): Stream {
    return this.#channels.read(channel, params, listener)
  }

  openTerminal<C extends StreamChannel>(
    terminal: TerminalId,
    channel: C,
    params: StreamParamsOf<C>,
    listener: TerminalListener
  ): TerminalStream {
    return this.#channels.readTerminal(terminal, channel, params, listener)
  }

  /** Follows what the list is made of. */
  #followSessions(): void {
    const active = (activity: SessionActivityState[]) => {
      const isFirst = this.#activity === null
      this.#activity = activity
      this.#answered()
      // The host sends it as it was, too, to say that a title or how much is
      // told of a session changed. The first was asked for together with the list.
      if (!isFirst) this.#list()
      this.#publish()
    }
    const overview = (read: SessionsOverview, fresh: boolean) => {
      this.#ahead = clockAhead(this.#ahead, read, this.#ports.clock.now(), fresh)
      const before = this.#live
      this.#live = read.sessions
      this.#answered()
      // It is all that is told of a session's new name.
      if (before && namesIn(before) !== namesIn(read.sessions)) this.#list()
      this.#publish()
    }
    const first = <C extends EventChannel>(channel: C, listener: ChannelListener<C>) =>
      this.#channels.follow(channel, null, listener as ChannelListener<EventChannel>, true)
    this.#followed = [
      first('session:activity', { snapshot: active, event: active, refused: () => active([]) }),
      first('sessions:overview', {
        snapshot: (read) => overview(read, false),
        event: (read) => overview(read, true),
        refused: () => {
          this.#live = []
          this.#answered()
          this.#publish()
        }
      }),
      first('session:exit', { event: (record) => this.#exited(record), missed: () => this.#missed() })
    ]
  }

  /** Some that ended were not told of. */
  #missed(): void {
    this.#asksCrashed = true
    this.#list()
  }

  /** A session ended, which shows at once. */
  #exited(record: SessionRecord): void {
    this.#ended.add(record.id)
    this.#records = this.#records?.filter(({ id }) => id !== record.id) ?? null
    const { parentId = null, outlive = false } = record
    // Before the first list nobody here knows whether its parent runs, and the host is asked.
    if (parentId !== null && outlive && !this.#records) this.#asksCrashed = true
    else if (isUsersCrash(parentId, outlive, (id) => this.#isRunning(id))) this.#keepCrashes([this.#crashIn(record)])
    this.#publish()
    this.#list()
  }

  #isRunning(sessionId: number): boolean {
    return this.#records?.some(({ id, kept }) => id === sessionId && kept !== true) ?? false
  }

  #crashIn(record: SessionRecord): HostSession | null {
    const [session] = sessionsOf([record], [], [], this.#ahead)
    return session ? crashOf(session, record, this.#ahead) : null
  }

  #keepCrashes(crashes: readonly (HostSession | null | undefined)[]): void {
    for (const crash of crashes) {
      if (!crash || this.#dismissed.includes(crash.id)) continue
      // One that was resumed and crashed again is there once.
      const others = this.#crashed.filter((each) => each.id !== crash.id && !isSameTalk(each, crash.conversationId))
      this.#crashed = [...others, crash]
    }
  }

  /** Asks which sessions crashed. Null where the host did not say. */
  async #askCrashed(): Promise<SessionRecord[] | null> {
    const { link } = this.#connector
    this.#asksCrashed = false
    try {
      return await this.request('session:crashed', null)
    } catch (error) {
      if (!(error instanceof RequestFailed)) throw error
      // The connection ended, and the next one asks again.
      if (error.kind === 'offline' || this.#connector.link !== link) throw error
      if (error.code === 'unknownChannel') this.#isOlder = true
      else {
        // It is asked again with the next list.
        this.#asksCrashed = true
        this.#ports.log('asking which sessions crashed', error)
      }
      return null
    }
  }

  /** Those that crashed are the ones the host says, and those that did since it was asked. */
  #takeCrashed(records: readonly SessionRecord[]): void {
    const since = this.#crashed.filter(({ id }) => this.#ended.has(id))
    this.#crashed = []
    this.#keepCrashes([...records.map((record) => this.#crashIn(record)).reverse(), ...since])
  }

  /**
   * Asks a host before 4.28 how the sessions ended that were shown and are not
   * among `records`: they did while the phone was away, or behind a gap.
   */
  async #askAfter(records: readonly SessionRecord[]): Promise<void> {
    const listed = new Set(records.map(({ id }) => id))
    const known = new Set(this.#crashed.map(({ id }) => id))
    const gone = this.#isElsewhere
      ? []
      : this.sessions.get().list.filter(({ id }) => !listed.has(id) && !this.#ended.has(id) && !known.has(id))
    if (gone.length === 0) return
    const { link } = this.#connector
    try {
      const endings = await this.request('session:endings', { ids: gone.map(({ id }) => id) })
      if (this.#connector.link !== link) return
      const byId = new Map(endings.map((ending) => [ending.id, ending]))
      this.#keepCrashes(
        gone.map((session) => {
          const ending = byId.get(session.id)
          const isUsers = isUsersCrash(session.parentId, session.outlives, (id) => listed.has(id))
          return ending && isUsers ? crashOf(session, ending, this.#ahead) : null
        })
      )
    } catch (error) {
      // The connection ended, and the next one asks again.
      if (error instanceof RequestFailed && error.kind === 'offline') throw error
      // An older host cannot say.
      this.#ports.log('asking how sessions ended', error)
    }
  }

  #followTerminals(): void {
    const told = (list: PlainTerminal[]) => this.#terminals.told(list)
    this.#followed.push(
      // An older host lists none.
      this.subscribe('pterm:list', null, { snapshot: told, event: told, refused: () => told([]) })
    )
  }

  #followPanels(): void {
    const panels = this.#panels
    const [told, toldGroups] = [panels.told.bind(panels), panels.toldGroups.bind(panels)]
    this.#followed.push(
      // An older host keeps none.
      this.subscribe('panels:list', null, { snapshot: told, event: told, refused: () => panels.startOver() }),
      this.subscribe('groups:list', null, { snapshot: toldGroups, event: toldGroups, refused: () => panels.startOver() })
    )
  }

  /** Keeps the way there as it is now, which a connection finds only while it is open, before it is left. */
  #keepWay(): void {
    const [known, way] = [this.#known, this.#connector.link?.way()]
    if (!known || !way || JSON.stringify(known.way) === JSON.stringify(way)) return
    this.#known = { ...known, way }
    this.owner.learned(this.saved)
  }

  /** Follows how the host is reached from anywhere, and keeps its address. */
  #followRoute(): void {
    const told = (route: RouteState) => {
      this.route.set(route)
      const known = this.#known
      if (this.host.get().door) return this.#moveDoor(route.address)
      // One that cannot do it for now is still there afterwards.
      if (!known || (route.address === null && route.problem !== null)) return
      if (JSON.stringify(known.route ?? null) === JSON.stringify(route.address)) return
      this.#known = { ...known, route: route.address }
      this.owner.learned(this.saved)
    }
    this.#followed.push(
      this.subscribe('route:state', null, { snapshot: told, event: told, refused: () => this.route.set(null) })
    )
  }

  /** Follows the relays to a host's own door. The door stays when it is shut: it is the same once it is open again. */
  #moveDoor(address: RouteAddress | null): void {
    const { id, name, door } = this.host.get()
    if (!door || !address) return
    const now = { endpoint: address.key, relays: address.relays }
    if (sameDoor(door, now)) return
    this.host.set({ id, name, door: now })
    if (now.endpoint !== door.endpoint) this.#ports.letGoDoor(door.endpoint)
    this.owner.learned(this.saved)
  }

  /** Asks for the list, once more after the answer when it is wanted meanwhile. */
  #list(): void {
    const { link } = this.#connector
    if (!link) return
    if (this.#listing !== 'no') {
      this.#listing = 'again'
      return
    }
    this.#listing = 'once'
    this.#ended.clear()
    this.#callOffList()
    const asks = this.#asksCrashed && !this.#isOlder
    const done = (records: SessionRecord[] | null, answered = true) => {
      if (this.#connector.link !== link) return
      let again = this.#listing === 'again'
      this.#listing = 'no'
      this.#listed = records !== null
      if (records) {
        // The first answers may be from before the host was asked to tell of what ends.
        const isUntold = this.#records?.some(({ id }) => !records.some((record) => record.id === id)) ?? false
        if (isUntold && !asks && !this.#isOlder) this.#asksCrashed = again = true
        this.#records = records.filter(({ id }) => !this.#ended.has(id))
        this.#isElsewhere = false
        this.#failures = 0
      }
      if (this.#opening && answered) {
        this.#opening.listed ??= this.#ports.clock.now()
        this.#answered()
      }
      this.#publish()
      if (!records) {
        this.#asksCrashed ||= asks
        this.#callOffList = this.#ports.clock.after(waitAfter(++this.#failures), () => this.#list())
      } else if (again) this.#list()
    }
    const listed = async () => {
      const [records, crashed] = await Promise.all([
        this.request('session:list', null),
        asks ? this.#askCrashed() : null
      ])
      if (this.#isOlder) await this.#askAfter(records)
      else if (crashed && this.#connector.link === link) this.#takeCrashed(crashed)
      return records
    }
    listed().then((records) => done(records), (error: unknown) => {
      const answered = !(error instanceof RequestFailed && error.kind === 'offline')
      if (answered) this.#ports.log('listing sessions', error)
      done(null, answered)
    })
  }

  /** Gives the connection its time to say something for as long as there is more to come, while the app is in front: behind, no timer can be trusted. */
  #limit(): void {
    this.#callOffLimit()
    this.#callOffLimit = () => {}
    const opening = this.#opening
    if (!opening || !this.#inFront || this.#cut >= MOST_CUT) return
    const { clock } = this.#ports
    const [limit, since] = [FIRST_ANSWERS * 2 ** this.#cut, clock.now()]
    const wait = (ms: number) => {
      this.#callOffLimit = clock.after(ms, () => {
        // What was silent while the app was behind says nothing of the connection.
        const silent = Math.min(opening.link.quiet(), clock.now() - since)
        if (silent < limit) return wait(limit - silent)
        this.#cut += 1
        this.#connector.unanswered(opening.link)
      })
    }
    wait(limit)
  }

  /** One of the first answers came. */
  #answered(): void {
    const opening = this.#opening
    if (!opening || opening.listed === null || !this.#activity || !this.#live) return
    this.#opening = null
    this.#cut = 0
    this.#callOffLimit()
    this.#say({ connected: true, times: { ...opening.steps, list: opening.listed - opening.since }, bytes: opening.link.received() }, opening.link)
    this.#channels.listed()
    // One that began between the two was in no list, and nothing more tells of it.
    const records = this.#records
    const isMissing = ({ id }: SessionActivityState) => !this.#ended.has(id) && !records?.some((record) => record.id === id)
    if (records && this.#activity.some(isMissing)) this.#list()
  }

  /** The connection ended before all of its first answers came. */
  #cutShort(): void {
    const opening = this.#opening
    if (!opening) return
    this.#opening = null
    this.#callOffLimit()
    this.#say({ connected: false, times: { ...opening.steps, list: this.#ports.clock.now() - opening.since } }, opening.link)
  }

  #say(tried: Tried, link: Link): void {
    this.#timings.add({ kind: 'connection', ...connectionTiming(tried, link, this.#network) })
    const line = inFull(tried)
    if (line === null) return
    this.tried.set(tried)
    this.#ports.note(line)
  }

  /** What an earlier connection was told, which this one says again. */
  #forget(): void {
    this.#callOffList()
    this.#records = null
    this.#activity = null
    this.#live = null
    this.#ended.clear()
    this.#listing = 'no'
    this.#listed = false
    this.#stood = false
    this.#asksCrashed = true
    this.#isOlder = false
    this.#failures = 0
    this.#terminals.lost()
    // What is shown was so for as long as that connection was good.
    const { asOf, current, ...shown } = this.sessions.get()
    if (current) this.sessions.set({ ...shown, asOf: Math.max(asOf ?? 0, this.#connector.goodAt), current: false })
  }

  /** Shows `sessions` with those that crashed. They are written down at once, as nothing says it twice. */
  #show({ crashed, ...sessions }: HostSessions): void {
    const isSame = JSON.stringify(crashed ?? []) === JSON.stringify(this.#crashed)
    this.sessions.set({ ...sessions, ...(this.#crashed.length > 0 && { crashed: isSame ? crashed : this.#crashed }) })
    if (!isSame) this.#save()
  }

  #publish(): void {
    if (!this.#records || !this.#activity || !this.#live) return
    const running = this.#records.filter(({ kept }) => kept !== true)
    this.#crashed = this.#crashed.filter(
      (crash) => !running.some(({ id, conversationId }) => id === crash.id || isSameTalk(crash, conversationId))
    )
    const list = sessionsOf(this.#records, this.#activity, this.#live, this.#ahead)
    const shown = this.sessions.get()
    const current = this.#listed
    const first = this.#cached === null
    if (
      (shown.current ?? false) !== current ||
      JSON.stringify([shown.list, shown.crashed ?? []]) !== JSON.stringify([list, this.#crashed])
    ) {
      const asOf = current || shown.current ? this.#ports.clock.now() : shown.asOf
      this.#show({ list, asOf, current, crashed: shown.crashed })
    }
    if (first) this.#save()
    // Until it is known which crashed, one that is told of here may have.
    if (!current || this.#stood || (this.#asksCrashed && !this.#isOlder)) return
    this.#stood = true
    this.#ports.push?.stand(this.id, [...list, ...this.#crashed])
  }

  #save(): void {
    const { list, asOf, crashed } = this.sessions.get()
    if (asOf === null || this.#stopped || this.owner.isTrial()) return
    // What a session waits on is its conversation's, and is not written down.
    const kept: HostSessions = {
      list: list.map((session) => ({ ...session, detail: null, prompt: undefined })),
      asOf,
      ...(crashed && { crashed }),
      ...(this.#dismissed.length > 0 && { dismissed: this.#dismissed })
    }
    const text = JSON.stringify(kept)
    if (text === this.#cached) return
    this.#cached = text
    this.#ports.cache.save(this.id, kept).catch((error: unknown) => {
      this.#ports.log('saving a session list', error)
    })
  }
}
