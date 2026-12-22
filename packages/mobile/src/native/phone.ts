import { addNetworkStateListener, getIpAddressAsync, getNetworkStateAsync, type NetworkState } from 'expo-network'
import { AppState } from 'react-native'
import type { Phone } from '../runtime/connection'
import type { Network } from '../runtime/ports'

/** The phone as it is now. */
export async function readPhone(): Promise<Phone> {
  return { inFront: inFront(), network: await networkOf(await getNetworkStateAsync()) }
}

/** Tells of each change to the network the phone is on, and of the app coming to the front or going behind. */
export function followPhone(from: Phone, changed: (phone: Phone) => void): void {
  let phone = from
  let reading = 0
  const now = (next: Partial<Phone>) => {
    phone = { ...phone, ...next }
    changed(phone)
  }
  AppState.addEventListener('change', () => now({ inFront: inFront() }))
  addNetworkStateListener((state) => {
    const read = ++reading
    void networkOf(state).then((network) => {
      if (read === reading) now({ network })
    })
  })
}

/** `inactive` is the app under a system sheet, still in front. */
function inFront(): boolean {
  return AppState.currentState !== 'background'
}

async function networkOf({ isConnected, type }: NetworkState): Promise<Network> {
  // Its address tells one Wi-Fi from another.
  const address = await getIpAddressAsync().catch(() => '')
  return { connected: isConnected ?? true, via: `${type ?? ''} ${address}` }
}
