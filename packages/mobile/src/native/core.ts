import Constants from 'expo-constants'
import type { Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import {
  AddKeyError,
  AddKeyError_Tags,
  addKey as addKeyThere,
  CloseReason_Tags,
  CodeError,
  CodeError_Tags,
  ConnectError,
  ConnectError_Tags,
  Connection,
  type Connected,
  type ConnectionListener,
  ConnectionState_Tags,
  OutOfDate,
  type HostCode as CoreCode,
  type LastWay,
  Reach,
  readCode as readThere,
  RequestError,
  RequestError_Tags,
  SignError,
  type SshSigner,
  type StreamEnd,
  StreamEnd_Tags,
  SubscriptionEnd_Tags,
  wait
} from '../../modules/mobile-core/src'
import { sshKey } from '../../modules/ssh-key/src'
import { type AddKey, type Dial, type FirstTime, type KnownHost, type KnownWay, type Link, type LinkEvents, type LinkReader, NotConnected } from '../runtime/ports'
import type { StepTimes } from '../runtime/steps'
import { type Host, type HostCode, type HostProblem, RequestFailed } from '../runtime/types'
import { deviceKey, KEY_COMMENT, publicPoint } from './keys'
import { keyOf } from './terminals'
import { buffer, pack, unpack } from '../runtime/packed'

export { doorLetGo as letGoDoor, networkChanged, terminalsLetGo as letGoTerminals } from '../../modules/mobile-core/src'

/** Calls `ring` once, `ms` from now, also while another app is over this one. Answers how to call it off. */
export function after(ms: number, ring: () => void): () => void {
  const waiting = new AbortController()
  const over = () => {
    if (!waiting.signal.aborted) ring()
  }
  void wait(ms, { signal: waiting.signal }).then(over, (error: unknown) => {
    if (!waiting.signal.aborted) throw error
  })
  return () => waiting.abort()
}

/** What the app draws, by the protocol's names. */
export const CAPABILITIES = ['terminal', 'files', 'pluginPages']

/** What a scanned or pasted text says: a code, no code of Floti's, or one that only a newer app reads. */
export function readCode(text: string): HostCode | 'notACode' | 'newer' {
  try {
    const code: CoreCode = readThere(text)
    return code
  } catch (error) {
    return CodeError.instanceOf(error) && error.tag === CodeError_Tags.Newer ? 'newer' : 'notACode'
  }
}

/** The keystore, as the core asks it to sign an SSH login. */
const signer: SshSigner = {
  async sign(data) {
    try {
      return buffer(await sshKey.sign(new Uint8Array(data)))
    } catch (error) {
      throw new SignError.Keystore({ reason: reasonOf(error) })
    }
  }
}

/** The core's connections, as the runtime holds them. */
export const dial: Dial = (host, known, events, first) => new CoreLink(host, known, events, first)

export const addKey: AddKey = async ({ host, port, user }, sshHostKey, password, signal) => {
  try {
    const sshPublicPoint = await publicPoint()
    await addKeyThere({ host, port, user, sshHostKey, sshPublicPoint, comment: KEY_COMMENT }, password, { signal })
    return null
  } catch (error) {
    if (!AddKeyError.instanceOf(error)) throw error
    switch (error.tag) {
      case AddKeyError_Tags.WrongPassword:
        return { kind: 'wrongPassword' }
      case AddKeyError_Tags.NoPassword:
        return { kind: 'noPassword' }
      case AddKeyError_Tags.NotAdded:
        return { kind: 'notAdded', reason: error.inner.reason }
      case AddKeyError_Tags.NotConnected:
        throw new NotConnected(problemOf(error.inner.error))
    }
  }
}

function listenerOf(events: LinkEvents): ConnectionListener {
  return {
    stateChanged: async (state) => {
      if (state.tag === ConnectionState_Tags.LoggedIn) events.loggedIn()
      if (state.tag !== ConnectionState_Tags.Closed) return
      const { reason } = state.inner
      if (reason.tag === CloseReason_Tags.HostClosed) events.closed({ kind: 'hostClosed' })
      if (reason.tag === CloseReason_Tags.Removed) events.closed({ kind: 'notLetIn' })
      if (reason.tag === CloseReason_Tags.Lost) events.closed({ kind: 'lost', reason: reason.inner.reason })
    }
  }
}

/** The way that led to a host last, as the core takes it. */
function lastOf(known: KnownHost | null): LastWay {
  const { byRoute = false, relay, direct = [] } = known?.way ?? {}
  return { byRoute, relay: relay?.url, relayMs: relay?.ms, direct: [...direct] }
}

function wayOf({ byRoute, relay, relayMs, direct }: LastWay): KnownWay {
  return {
    byRoute,
    ...(relay !== undefined && { relay: { url: relay, ms: relayMs ?? 0 } }),
    ...(direct.length > 0 && { direct })
  }
}

function madeOf({ pins, fingerprints, flotiPath, welcomeJson, way }: Connected): { welcome: Welcome; known: KnownHost } {
  const welcome = JSON.parse(welcomeJson) as Welcome
  return {
    welcome,
    known: {
      sshHostKey: pins.sshHostKey ?? null,
      flotiHostKey: pins.flotiHostKey ?? '',
      takesEarly: pins.takesEarly,
      flotiPath: flotiPath ?? null,
      way: wayOf(way),
      facts: {
        sshHostKey: fingerprints.sshHostKey ?? null,
        flotiHostKey: fingerprints.flotiHostKey,
        version: welcome.hostVersion
      }
    }
  }
}

class CoreLink implements Link {
  #connection: Connection | null = null
  #closed = false

  constructor(
    private readonly host: Host,
    private readonly known: KnownHost | null,
    private readonly events: LinkEvents,
    private readonly first: FirstTime
  ) {}

  async connect(): Promise<{ welcome: Welcome; known: KnownHost }> {
    try {
      const [reach, device] = await Promise.all([this.#reach(), deviceKey()])
      if (this.#closed) throw new NotConnected({ kind: 'lost', reason: 'it was closed' })
      const connection = new Connection(
        {
          reach,
          deviceKey: device,
          deviceName: Constants.deviceName,
          capabilities: CAPABILITIES,
          pins: {
            sshHostKey: this.known?.sshHostKey ?? this.first.sshHostKey ?? undefined,
            flotiHostKey: this.known?.flotiHostKey ?? this.first.code?.flotiHostKey,
            takesEarly: this.known?.takesEarly ?? false
          },
          hostId: this.host.id,
          last: lastOf(this.known)
        },
        signer,
        listenerOf(this.events)
      )
      this.#connection = connection
      return madeOf(await connection.connect())
    } catch (error) {
      throw ConnectError.instanceOf(error) ? new NotConnected(problemOf(error)) : error
    }
  }

  async #reach(): Promise<Reach> {
    const { address, door } = this.host
    if (door) return new Reach.Door({ door: { ...door, relays: [...door.relays] }, secret: this.first.code?.secret })
    return new Reach.Ssh({
      ...address,
      publicPoint: await publicPoint(),
      flotiPath: this.known?.flotiPath ?? undefined,
      route: this.known?.route ?? undefined
    })
  }

  steps(): StepTimes {
    if (!this.#connection) return {}
    const times = this.#connection.stepTimes()
    return {
      lookup: times.lookupMs,
      tcp: times.tcpMs,
      keyExchange: times.keyExchangeMs,
      signIn: times.signInMs,
      floti: times.flotiMs,
      welcome: times.welcomeMs
    }
  }

  async request(channel: string, payload: unknown): Promise<unknown> {
    try {
      return unpack(await this.#made().request(channel, pack(payload)))
    } catch (error) {
      throw requestFailed(error)
    }
  }

  subscribe(...[channel, key, subscriber]: Parameters<Link['subscribe']>): () => void {
    try {
      const subscription = this.#made().subscribe(channel, key === null ? undefined : JSON.stringify(key), {
        snapshot: async (state) =>
          subscriber.snapshot(unpack(state), () => {
            const came = subscription.snapshotCame()
            return came ? { first: came.firstMs, whole: came.wholeMs } : null
          }),
        event: async (payload) => subscriber.event(unpack(payload)),
        missed: async () => subscriber.missed(),
        ended: async (end) => {
          switch (end.tag) {
            case SubscriptionEnd_Tags.ConnectionClosed:
              return subscriber.ended(null)
            case SubscriptionEnd_Tags.Refused:
            case SubscriptionEnd_Tags.Failed:
              return subscriber.ended(end.inner.reason)
          }
        }
      })
      return () => subscription.unsubscribe()
    } catch (error) {
      throw requestFailed(error)
    }
  }

  openStream(...[channel, params, reader]: Parameters<Link['openStream']>): ReturnType<Link['openStream']> {
    try {
      const stream = this.#made().openStream(channel, JSON.stringify(params), {
        data: async (bytes) => reader.data(new Uint8Array(bytes)),
        ended: async (end) => reader.ended(endOf(end))
      })
      return { write: (bytes) => stream.write(buffer(bytes)), close: () => stream.close() }
    } catch (error) {
      throw requestFailed(error)
    }
  }

  openTerminal(...[terminal, channel, params, reader]: Parameters<Link['openTerminal']>): ReturnType<Link['openTerminal']> {
    try {
      const stream = this.#made().openTerminal(keyOf(this.host.id, terminal), channel, JSON.stringify(params), {
        shown: async () => reader.shown(),
        ready: async () => reader.ready(),
        sized: async (cols, rows) => reader.sized({ cols, rows }),
        letGo: async () => reader.letGo(),
        ended: async (end) => reader.ended(endOf(end))
      })
      return { write: (bytes) => stream.write(buffer(bytes)), close: () => stream.close(), closed: () => stream.closed() }
    } catch (error) {
      throw requestFailed(error)
    }
  }

  received(): number {
    return Number(this.#connection?.received().bytes ?? 0)
  }

  quiet(): number {
    return Number(this.#connection?.received().quietMs ?? 0)
  }

  way(): KnownWay | null {
    const way = this.#connection?.way()
    return way ? wayOf(way) : null
  }

  relayed(): boolean {
    return this.#connection?.isRelayed() ?? false
  }

  async probe(ms: number): Promise<boolean> {
    return (await this.#connection?.probe(ms)) ?? false
  }

  close(): void {
    if (this.#closed) return
    this.#closed = true
    // It ends whether or not its last bytes could be sent.
    this.#connection?.close().catch(() => {})
  }

  #made(): Connection {
    if (!this.#connection || this.#closed) throw new RequestFailed('offline', null, 'the host is not connected')
    return this.#connection
  }
}

function endOf(end: StreamEnd): Parameters<LinkReader['ended']>[0] {
  if (end.tag === StreamEnd_Tags.ConnectionClosed) return { by: 'connection' }
  return { by: 'host', reason: end.inner.reason ?? null }
}

function requestFailed(error: unknown): RequestFailed {
  if (error instanceof RequestFailed) return error
  if (!RequestError.instanceOf(error)) return new RequestFailed('bad', null, reasonOf(error))
  switch (error.tag) {
    case RequestError_Tags.Closed:
      return new RequestFailed('offline', null, 'the connection ended')
    case RequestError_Tags.Refused:
      return new RequestFailed('refused', error.inner.code, error.inner.reason)
    case RequestError_Tags.BadPayload:
      return new RequestFailed('bad', null, error.inner.reason)
  }
}

function problemOf(error: ConnectError): HostProblem {
  switch (error.tag) {
    case ConnectError_Tags.Unreachable:
      return { kind: 'unreachable', reason: error.inner.reason }
    case ConnectError_Tags.NoCommonAlgorithm:
      return { kind: 'noCommonAlgorithm', reason: error.inner.reason }
    case ConnectError_Tags.SshKeyRefused:
      return { kind: 'sshKeyRefused', hostKey: error.inner.hostKey, fingerprint: error.inner.fingerprint }
    case ConnectError_Tags.SshHostKeyChanged:
      return { kind: 'sshHostKeyChanged', pinned: error.inner.pinned, offered: error.inner.offered }
    case ConnectError_Tags.RouteElsewhere:
      return { kind: 'routeElsewhere' }
    case ConnectError_Tags.FlotiNotFound:
      return { kind: 'flotiNotFound' }
    case ConnectError_Tags.NoHostRunning:
      return { kind: 'noHostRunning' }
    case ConnectError_Tags.HostKeyChanged:
      return { kind: 'hostKeyChanged', pinned: error.inner.pinned, offered: error.inner.offered }
    case ConnectError_Tags.VersionMismatch:
      return { kind: 'versionMismatch', update: error.inner.update === OutOfDate.App ? 'app' : 'host' }
    case ConnectError_Tags.NotLetIn:
      return { kind: 'notLetIn' }
    case ConnectError_Tags.CodeSpent:
      return { kind: 'codeSpent' }
    case ConnectError_Tags.HostFull:
      return { kind: 'hostFull' }
    case ConnectError_Tags.SigningFailed:
      return { kind: 'signingFailed', reason: error.inner.reason }
    case ConnectError_Tags.Closed:
      return { kind: 'lost', reason: 'it was closed' }
    case ConnectError_Tags.InvalidOptions:
    case ConnectError_Tags.Failed:
      return { kind: 'failed', reason: error.inner.reason }
  }
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}
