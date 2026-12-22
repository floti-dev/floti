import { addNetworkStateListener, getIpAddressAsync, getNetworkStateAsync, type NetworkState } from 'expo-network'
import { AppState } from 'react-native'
import type { Phone } from '../runtime/connection'
import type { Network } from '../runtime/ports'

/**
 * Tells of each change to the network the phone is on, and of the app coming to
 * the front or going behind. Answers the phone as it is once both are followed.
 */
export async function followPhone(changed: (phone: Phone) => void): Promise<Phone> {
  let network: Network | null = null
  let reading = 0
  const tell = () => {
    if (network) changed({ inFront: inFront(), network })
  }
  AppState.addEventListener('change', tell)
  addNetworkStateListener((state) => {
    const read = ++reading
    void networkOf(state).then((now) => {
      if (read !== reading) return
      network = now
      tell()
    })
  })
  const first = await networkOf(await getNetworkStateAsync())
  // A change told meanwhile is the newer.
  network ??= first
  return { inFront: inFront(), network }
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
