import { Platform } from 'react-native'
import type { HostId } from '../runtime/types'
import { androidOrigin, iosOrigin } from './address'
import { WRAPPER, WRAPPER_PAGE, WRAPPER_SCRIPT } from './runtime.generated'

/**
 * Where a plugin's pages live on this phone. Android's WebView keeps two
 * plugins apart only on https origins, whose every request the app answers. An
 * iPhone's lets the app answer only a scheme of its own.
 */
export function pluginOrigin(host: HostId, plugin: string): string {
  return Platform.OS === 'ios' ? iosOrigin(host, plugin) : androidOrigin(host, plugin)
}

/** The app's own page around a plugin's, and what is to run beside it where it does not run in it. */
export const outerPage = Platform.OS === 'ios' ? { wrapper: WRAPPER_PAGE, script: WRAPPER_SCRIPT } : { wrapper: WRAPPER, script: '' }
