import * as SecureStore from 'expo-secure-store'
import { authorizedKey, keyFingerprint, newDeviceKey } from '../../modules/mobile-core/src'
import { sshKey } from '../../modules/ssh-key/src'
import { buffer } from '../runtime/packed'

const DEVICE_KEY = 'device-key'

/**
 * On iOS an item stays on this phone: it is never synced or restored to another
 * one. It is readable from the first unlock after a start, as iOS may start the
 * app for a notification while the phone is locked.
 */
export const THIS_PHONE_ONLY: SecureStore.SecureStoreOptions = {
  keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY
}

/** The public half of the phone's SSH key, as the user meets it. */
export interface PhoneKey {
  /** The line to add to `authorized_keys` on a host's computer. */
  readonly line: string
  /** As `ssh-keygen -l` writes it. */
  readonly fingerprint: string
}

/** What the phone's key is called on a host's computer. */
export const KEY_COMMENT = 'floti-phone'

export const phoneKey = once(async (): Promise<PhoneKey> => {
  const point = await publicPoint()
  return { line: authorizedKey(point, KEY_COMMENT), fingerprint: keyFingerprint(point) }
})

/** The SSH key's public point, uncompressed. */
export const publicPoint = once(async () => buffer(await sshKey.publicPoint()))

/** The phone's Noise device key, made once and kept in the OS's secure storage. */
export const deviceKey = once(async (): Promise<ArrayBuffer> => {
  const saved = await SecureStore.getItemAsync(DEVICE_KEY)
  if (saved) return buffer(Uint8Array.from(JSON.parse(saved) as number[]))
  const made = newDeviceKey()
  await SecureStore.setItemAsync(DEVICE_KEY, JSON.stringify([...new Uint8Array(made)]), THIS_PHONE_ONLY)
  return made
})

/** Hosts connect at the same time, and must not each make the key. One that failed is made again. */
function once<T>(make: () => Promise<T>): () => Promise<T> {
  let made: Promise<T> | null = null
  return () => {
    made ??= make().catch((error: unknown) => {
      made = null
      throw error
    })
    return made
  }
}
