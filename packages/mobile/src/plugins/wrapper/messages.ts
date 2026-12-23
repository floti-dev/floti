/**
 * What crosses between the app and its wrapper page. The wrapper holds the
 * plugin's page and passes on what that page says, so what is in a call is a
 * plugin's word. What the wrapper says of itself is the app's own.
 */

/** Where a page is, as `floti.context` tells it. */
export interface PageContext {
  readonly plugin: string
  readonly surface: 'panel' | 'tab'
  readonly name: string
  readonly params: Readonly<Record<string, string | number | boolean>>
}

export type CallAnswer =
  | { readonly ok: true; readonly value: unknown }
  | { readonly ok: false; readonly code: string; readonly message: string }

export type ToWrapper =
  /** The page to hold, once. */
  | {
      readonly t: 'open'
      readonly url: string
      readonly title: string
      readonly context: PageContext
      readonly theme: unknown
      readonly visible: boolean
    }
  | ({ readonly t: 'result'; readonly id: number } & CallAnswer)
  | { readonly t: 'event'; readonly name: string; readonly data: unknown }

export type FromWrapper =
  /** It can be given a page. */
  | { readonly t: 'ready' }
  /** The page is drawn, or did not load, or ended. */
  | { readonly t: 'page'; readonly state: 'shown' | 'notLoaded' | 'ended' }
  /** `id` is the wrapper's, never used twice. `active` is whether the user touched the page a moment ago, by the browser, `at` the wrapper's own time, epoch ms. */
  | {
      readonly t: 'call'
      readonly id: number
      readonly method: string
      readonly args: readonly unknown[]
      readonly active: boolean
      readonly at: number
    }
  /** The page called it off, or went away. */
  | { readonly t: 'cancel'; readonly id: number }
  | { readonly t: 'title'; readonly title: string | null }
