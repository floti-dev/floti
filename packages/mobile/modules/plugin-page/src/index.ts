import { requireNativeModule, requireNativeView } from 'expo'
import type { ComponentType, Ref } from 'react'
import type { NativeSyntheticEvent, ViewProps } from 'react-native'

/** What the page asked its origin for: `path` as the address has it, percent-encoded, from its first `/`. */
export interface Asked {
  readonly id: number
  readonly path: string
}

export interface Said {
  /** What to `take` the message by, once. */
  readonly id: number
  /** When the view last saw the user tap it, epoch ms, or 0. */
  readonly tapped: number
}

/** The view's own methods. */
export interface PluginPageHandle {
  /** Answers what the page asked for. The page's `headers` are added to it. */
  answer(id: number, status: number, contentType: string, body: Uint8Array): Promise<void>
  /** The message `said` told of, from the wrapper page alone. */
  take(id: number): Promise<Uint8Array | null>
  /** Sends the wrapper page a message. */
  send(message: Uint8Array): Promise<void>
}

export interface PluginPageProps extends ViewProps {
  ref?: Ref<PluginPageHandle>
  /**
   * The wrapper page, whole, and the one origin it may frame. On an iPhone the page is empty, and `script` is run
   * apart from what runs in it. `headers` go with every answer from that origin, its content policy among them:
   * a page given none may do nothing. `sideways` is run in every frame on Android, before what the page runs, and says
   * which ways a finger moves something there. Set once: another page is another view.
   */
  page: {
    readonly wrapper: string
    readonly script: string
    readonly sideways: string
    readonly origin: string
    readonly headers: Readonly<Record<string, string>>
  }
  onAsked(event: NativeSyntheticEvent<Asked>): void
  onSaid(event: NativeSyntheticEvent<Said>): void
  /** The page's process ended, or it said more than the app could take. This view shows nothing more. */
  onStopped(event: NativeSyntheticEvent<object>): void
}

interface PluginPages {
  /** Whether the phone's WebView can hold a page. One too old cannot. */
  readonly supported: boolean
  /** Deletes what pages of `origin` stored, and answers whether it did. */
  forget(origin: string): Promise<boolean>
  /** The shape of a plugin's icon as a PNG of `side` px, or null for one that cannot be drawn. */
  glyph(address: string, side: number): Promise<string | null>
  /** Whether the phone's home screen takes a page. An iPhone's never does. */
  canPin(): Promise<boolean>
  /** Asks the user whether to put `link` on the home screen. `color` is the icon's, on `ground`, both as `processColor` gives them. */
  pin(link: string, label: string, icon: string | null, color: number, ground: number): Promise<boolean>
  /** The links there that open. */
  pinned(): Promise<string[]>
  /** Turns off what cannot be taken away: `why` is said to who opens one. */
  disable(links: readonly string[], why: string): Promise<void>
}

export const pluginPages: PluginPages = requireNativeModule<PluginPages>('FlotiPluginPage')

/**
 * A page of a plugin or an artifact in a WebView that never reaches the network: what the page
 * asks its own origin for is told to `onAsked`, and anything else is not loaded.
 */
export const PluginPageView: ComponentType<PluginPageProps> = requireNativeView<PluginPageProps>('FlotiPluginPage')
