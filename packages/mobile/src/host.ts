import * as SecureStore from 'expo-secure-store'
import type { SessionRecord } from '../../../crates/floti-protocol/generated/floti-protocol.generated'
import {
  authorizedKey,
  connect,
  newDeviceKey,
  type Pins,
  SignError,
  type SshSigner
} from '../modules/mobile-core/src'
import { type KeyProtection, sshKey } from '../modules/ssh-key/src'

/** Where a host's SSH server is and who to be there. */
export interface HostAddress {
  host: string
  port: number
  user: string
}

const DEVICE_KEY = 'device-key'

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

/** Connects to a host, lists its sessions and leaves. */
export async function listSessions(address: HostAddress): Promise<{ sessions: SessionRecord[]; pins: Pins }> {
  const pinsKey = pinsKeyOf(address)
  const saved = await SecureStore.getItemAsync(pinsKey)
  const connection = await connect(
    {
      ...address,
      sshPublicPoint: buffer(await sshKey.publicPoint()),
      deviceKey: await deviceKey(),
      deviceName: undefined,
      pins: saved ? (JSON.parse(saved) as Pins) : { sshHostKey: undefined, flotiHostKey: undefined }
    },
    signer
  )
  try {
    const pins = connection.pins()
    await SecureStore.setItemAsync(pinsKey, JSON.stringify(pins))
    const sessions = JSON.parse(await connection.request('session:list', 'null')) as SessionRecord[]
    return { sessions, pins }
  } finally {
    await connection.close()
  }
}

/** The phone's Noise device key, made once and kept in the OS's secure storage. */
async function deviceKey(): Promise<ArrayBuffer> {
  const saved = await SecureStore.getItemAsync(DEVICE_KEY)
  if (saved) return buffer(Uint8Array.from(JSON.parse(saved) as number[]))
  const made = newDeviceKey()
  await SecureStore.setItemAsync(DEVICE_KEY, JSON.stringify([...new Uint8Array(made)]))
  return made
}

/** A secure-store key holds only letters, digits, `.`, `-` and `_`. */
function pinsKeyOf({ host, port, user }: HostAddress): string {
  const text = [user, host, port].join('\n')
  return `pins.${[...new TextEncoder().encode(text)].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`
}

/** `bytes` alone, whatever larger buffer they are a view of. */
function buffer(bytes: Uint8Array): ArrayBuffer {
  return new Uint8Array(bytes).buffer
}
