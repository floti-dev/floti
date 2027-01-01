import { addNetworkStateListener, getIpAddressAsync, getNetworkStateAsync, type NetworkState, NetworkStateType } from 'expo-network'
import { AppState } from 'react-native'
import { localPage } from '../../modules/local-page/src'
import type { Phone } from '../runtime/connection'
import type { Network } from '../runtime/ports'

/**
 * Tells of each change to the network the phone is on, and of the app coming to
 * the front or going behind. A page of a session's server is the app's own, so the
 * app is in front while one is in sight. Answers the phone as it is once both are followed.
 */
export async function followPhone(changed: (phone: Phone) => void): Promise<Phone> {
  let network: Network | null = null
  let reading = 0
  let paged = false
  const tell = () => {
    if (network) changed({ inFront: paged || inFront(), network })
  }
  const page = (shown: boolean) => {
    paged = shown
    tell()
  }
  AppState.addEventListener('change', tell)
  localPage.addListener('shown', ({ shown }) => page(shown))
  localPage.addListener('left', () => page(false))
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
  return { inFront: paged || inFront(), network }
}

/** `inactive` is the app under a system sheet, still in front. */
function inFront(): boolean {
  return AppState.currentState !== 'background'
}

async function networkOf({ isConnected, type }: NetworkState): Promise<Network> {
  // Its address tells one Wi-Fi from another.
  const address = await getIpAddressAsync().catch(() => '')
  return { connected: isConnected ?? true, via: `${type ?? ''} ${address}`, kind: kindOf(type) }
}

function kindOf(type: NetworkStateType | undefined): Network['kind'] {
  switch (type) {
    case NetworkStateType.WIFI:
      return 'wifi'
    case NetworkStateType.CELLULAR:
      return 'mobile'
    case undefined:
    case NetworkStateType.NONE:
    case NetworkStateType.UNKNOWN:
      return 'unknown'
    default:
      return 'other'
  }
}
