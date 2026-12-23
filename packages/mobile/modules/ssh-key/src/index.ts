import { requireNativeModule } from 'expo'

/** Where the key lives. Only the first three are hardware of the phone's, the last of them an iPhone's. */
export type KeyProtection = 'strongbox' | 'tee' | 'enclave' | 'software' | 'unknown'

/**
 * The phone's SSH key, held by the OS keystore: ECDSA on P-256, made the
 * first time it is asked for. The private half has no way out of it.
 */
interface SshKey {
  /** The public point, uncompressed: 65 bytes, 0x04 then x and y. */
  publicPoint(): Promise<Uint8Array>
  protection(): Promise<KeyProtection>
  /** ECDSA over the SHA-256 of `data`, in DER. */
  sign(data: Uint8Array): Promise<Uint8Array>
}

export const sshKey: SshKey = requireNativeModule<SshKey>('FlotiSshKey')
