import { installSideways } from './sideways'

/** What the page view hears, in every frame until this takes it from the page. */
const { flotiWays } = window as unknown as { flotiWays?: { postMessage(ways: string): void } }
if (flotiWays) {
  Reflect.deleteProperty(window, 'flotiWays')
  installSideways(window, (ways) => flotiWays.postMessage(ways))
}
