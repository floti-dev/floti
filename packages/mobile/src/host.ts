import * as SecureStore from 'expo-secure-store'
import type {
  ConversationEvent,
  ConversationSnapshot,
  HostSessionKey,
  SessionRecord,
  SessionStreamOpen
} from '../../../crates/floti-protocol/generated/floti-protocol.generated'
import {
  authorizedKey,
  type CloseReason,
  Connection,
  ConnectionState,
  newDeviceKey,
  type Pins,
  SignError,
  type SshSigner,
  type StreamEnd,
  type SubscriptionEnd
} from '../modules/mobile-core/src'
import { type KeyProtection, sshKey } from '../modules/ssh-key/src'

/** Where a host's SSH server is and who to be there. */
export interface HostAddress {
  host: string
  port: number
  user: string
}

const DEVICE_KEY = 'device-key'

/** On iOS an item stays on this phone: it is never synced or restored to another one. */
const THIS_PHONE_ONLY: SecureStore.SecureStoreOptions = {
  keychainAccessible: SecureStore.WHEN_UNLOCKED_THIS_DEVICE_ONLY
}

/** What a connection to a host leaves for the next one. */
interface KnownHost {
  pins: Pins
  flotiPath: string | undefined
}

const NOTHING_KNOWN: KnownHost = { pins: { sshHostKey: undefined, flotiHostKey: undefined }, flotiPath: undefined }

/** The keystore, as the core asks it to sign an SSH login. */
const signer: SshSigner = {
  async sign(data) {
    try {
      return buffer(await sshKey.sign(new Uint8Array(data)))
    } catch (error) {
      throw new SignError.Keystore({ reason: error instanceof Error ? error.message : String(error) })
    }
  }
}

/** The line to add to `authorized_keys` on a host's computer. */
export async function phoneKey(): Promise<{ line: string; protection: KeyProtection }> {
  const point = await sshKey.publicPoint()
  return { line: authorizedKey(buffer(point), 'floti-phone'), protection: await sshKey.protection() }
}

/** Connects to a host, and says how that ends whenever it does. The caller closes it. */
export async function openHost(address: HostAddress, onEnd: (reason: CloseReason) => void): Promise<Connection> {
  const knownAs = savedUnder(address)
  const saved = await SecureStore.getItemAsync(knownAs)
  const known = saved ? (JSON.parse(saved) as KnownHost) : NOTHING_KNOWN
  const connection = new Connection(
    {
      ...address,
      sshPublicPoint: buffer(await sshKey.publicPoint()),
      deviceKey: await deviceKey(),
      deviceName: undefined,
      capabilities: ['terminal'],
      pins: known.pins,
      flotiPath: known.flotiPath
    },
    signer,
    {
      async stateChanged(state) {
        if (ConnectionState.Closed.instanceOf(state)) onEnd(state.inner.reason)
      }
    }
  )
  const { pins, flotiPath } = await connection.connect()
  const learned: KnownHost = { pins, flotiPath }
  await SecureStore.setItemAsync(knownAs, JSON.stringify(learned), THIS_PHONE_ONLY)
  return connection
}

/** The host's sessions. */
export async function listSessions(connection: Connection): Promise<SessionRecord[]> {
  return JSON.parse(await connection.request('session:list', 'null')) as SessionRecord[]
}

/** Follows what is said in a session: every block so far, again at each change. Answers how to stop. */
export function followConversation(
  connection: Connection,
  hostSessionId: number,
  onChange: (conversation: ConversationSnapshot) => void,
  onEnd: (reason: SubscriptionEnd) => void
): () => void {
  let held: ConversationSnapshot = { state: 'none', conversationId: null, blocks: [], hasEarlier: false }
  const show = (next: ConversationSnapshot) => {
    held = next
    onChange(next)
  }
  const key: HostSessionKey = { hostSessionId }
  const subscription = connection.subscribe('session:conversation', JSON.stringify(key), {
    async snapshot(json) {
      show(JSON.parse(json) as ConversationSnapshot)
    },
    async event(json) {
      show(changed(held, JSON.parse(json) as ConversationEvent))
    },
    async missed() {},
    async ended(reason) {
      onEnd(reason)
    }
  })
  return () => subscription.unsubscribe()
}

function changed(held: ConversationSnapshot, event: ConversationEvent): ConversationSnapshot {
  switch (event.event) {
    case 'append':
      return { ...held, blocks: [...held.blocks, ...event.blocks] }
    case 'update':
      return { ...held, blocks: held.blocks.map((block) => (block.id === event.block.id ? event.block : block)) }
    case 'reset':
      return event.snapshot
  }
}

/** Watches a session's terminal, typing nothing in it. Answers how to stop. */
export function watchTerminal(
  connection: Connection,
  id: number,
  onBytes: (bytes: Uint8Array) => void,
  onEnd: (reason: StreamEnd) => void
): () => void {
  const open: SessionStreamOpen = { id, watch: true }
  const stream = connection.openStream('session:data', JSON.stringify(open), {
    async data(bytes) {
      onBytes(new Uint8Array(bytes))
    },
    async ended(reason) {
      onEnd(reason)
    }
  })
  return () => stream.close()
}

/** The phone's Noise device key, made once and kept in the OS's secure storage. */
async function deviceKey(): Promise<ArrayBuffer> {
  const saved = await SecureStore.getItemAsync(DEVICE_KEY)
  if (saved) return buffer(Uint8Array.from(JSON.parse(saved) as number[]))
  const made = newDeviceKey()
  await SecureStore.setItemAsync(DEVICE_KEY, JSON.stringify([...new Uint8Array(made)]), THIS_PHONE_ONLY)
  return made
}

/** A secure-store key holds only letters, digits, `.`, `-` and `_`. */
function savedUnder({ host, port, user }: HostAddress): string {
  const text = [user, host, port].join('\n')
  return `host.${[...new TextEncoder().encode(text)].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`
}

/** `bytes` alone, whatever larger buffer they are a view of. */
function buffer(bytes: Uint8Array): ArrayBuffer {
  return new Uint8Array(bytes).buffer
}
