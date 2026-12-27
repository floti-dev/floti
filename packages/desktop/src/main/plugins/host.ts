import type { BrowserWindow, WebContents } from 'electron'
import type { FlotiTheme } from '@floti-dev/plugin-sdk'
import type { PluginRuntime } from './protocol'

/**
 * What the desktop keeps of plugins for its own pages.
 *
 * The host keeps the plugin registry - the folders, their switches, settings,
 * secrets, services, backgrounds and page files - and answers every bridge
 * call and every session's call to a plugin's tool (`host/plugins.ts`). What
 * stays here is what concerns the pages the desktop draws: the runtime they
 * are served (`protocol.ts`), the theme they paint in, and which web
 * contents may frame them: the window.
 */

export interface PluginHostOptions {
  /** The app's window: the page that frames plugins. */
  window: () => BrowserWindow | null
  /** Whether a web contents is a panel's window, which frames the plugin in that panel. */
  isPanelWindow?: (contentsId: number) => boolean
  /** The theme a page paints first; it is kept current from the window after that. */
  theme: () => FlotiTheme
  /** The bridge script and primitives stylesheet, as served under `/__floti/`. */
  bridge: string
  stylesheet: string
  /** The typefaces the stylesheet names, by the file name they are served under. */
  faces: Readonly<Record<string, () => Buffer>>
}

export interface PluginHost {
  /** A theme or shape change, for the window that frames plugins. */
  pushTheme(theme: FlotiTheme): void
  /** Whether a web contents is a desktop page that frames plugins: the window, or a panel's. */
  framesPlugins(contentsId: number): boolean
  runtime: PluginRuntime
}

export function createPluginHost(options: PluginHostOptions): PluginHost {
  const windowContents = (): WebContents | null => {
    const win = options.window()
    return win === null || win.isDestroyed() ? null : win.webContents
  }

  return {
    pushTheme(theme) {
      const contents = windowContents()
      if (contents !== null && !contents.isDestroyed()) contents.send('plugins:theme', theme)
    },

    framesPlugins: (contentsId) => windowContents()?.id === contentsId || options.isPanelWindow?.(contentsId) === true,

    runtime: {
      bridge: () => options.bridge,
      css: () => options.stylesheet,
      face: (name) => (Object.hasOwn(options.faces, name) ? (options.faces[name]?.() ?? null) : null),
      boot: () => JSON.stringify({ theme: options.theme() })
    }
  }
}
