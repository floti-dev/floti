import { type NativeModule, requireNativeModule } from 'expo'

/**
 * `shown`: on Android, whether the page is in sight. The app's process, its connections and its listeners are kept
 * for that long. A browser that cannot do that does not say. `left`: the user closed the page, or is back in the app
 * with no small window of it.
 */
declare class FlotiLocalPage extends NativeModule<{ shown: (now: { shown: boolean }) => void; left: () => void }> {
  /** Opens `address` in the phone's browser, over the app, its bar in `ground` as `processColor` gives it. */
  show(address: string, ground: number): Promise<void>
}

export const localPage = requireNativeModule<FlotiLocalPage>('FlotiLocalPage')
