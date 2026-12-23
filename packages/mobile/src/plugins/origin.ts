import { Platform } from 'react-native'
import type { HostId } from '../runtime/types'
import { androidOrigin } from './address'

/**
 * Where a plugin's pages live on this phone. Android's WebView keeps two
 * plugins apart only on https origins, whose every request the app answers.
 */
export function pluginOrigin(host: HostId, plugin: string): string {
  if (Platform.OS === 'android') return androidOrigin(host, plugin)
  throw new Error(`Plugin pages are not made for ${Platform.OS}`)
}
