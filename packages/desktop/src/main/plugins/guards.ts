import { session, type MediaAccessPermissionRequest, type WebContents, type WebFrameMain } from 'electron'
import { artifactOriginOf } from '../../shared/artifacts/origin'
import { formatPluginOrigin, parsePluginOrigin } from '../../shared/plugins/origin'

/**
 * What a plugin frame may do to the browser around it.
 *
 * A plugin page is sandboxed by its iframe (no top navigation, no popups, no
 * downloads, no modal dialogs) and closed off from the network by its CSP. Two
 * things neither of those reaches are settled here, in main, where a page
 * cannot argue with them.
 */

/**
 * `floti-plugin://<id>` for This PC's plugin, `floti-plugin://<id>.<label>`
 * for a remote host's (`shared/plugins/origin.ts`), or null for anything not
 * on the plugin scheme. Each host and plugin is an origin of its own, so the
 * rules below keep a frame on its own host's plugin as well as its own
 * plugin.
 */
export function pluginOriginOf(url: string | null | undefined): string | null {
  // Node gives a scheme it does not know an opaque origin, so the origin is
  // spelled out from the authority rather than read from `URL.origin`.
  const parsed = parsePluginOrigin(url)
  return parsed === null ? null : formatPluginOrigin(parsed)
}

export interface FrameNavigation {
  /** Where the frame is going. */
  target: string
  /** The origin the frame is on now; null when it could not be read. */
  frameOrigin: string | null
  /** The origin of the frame that started the navigation; null when there was none, or it is gone. */
  initiatorOrigin: string | null
  /** The navigation was started by the top of a desktop page that frames plugins - the relay making or reloading a frame. */
  initiatorIsDesktop: boolean
  /** The web contents is a desktop page that frames plugins: the window, or the background host. */
  framesPlugins: boolean
}

/**
 * Whether a subframe navigation may go ahead.
 *
 * A frame on a plugin's origin stays on that origin: it can move between its
 * own pages, and nowhere else - not to a website, which would put a page
 * outside the plugin's CSP inside the desktop's window, and not to another plugin,
 * whose origin and storage it would then be. Only Floti's own page puts a
 * frame on a plugin's origin in the first place, and only in a page that
 * frames plugins. Everything else is not this guard's business.
 */
export function pluginNavigationAllowed(navigation: FrameNavigation): boolean {
  const target = pluginOriginOf(navigation.target)
  const current = pluginOriginOf(navigation.frameOrigin === null ? null : `${navigation.frameOrigin}/`)
  if (target === null && current === null) return true
  if (target === null) return false
  if (!navigation.framesPlugins) return false
  if (navigation.initiatorIsDesktop) return true
  return navigation.initiatorOrigin === target && current === target
}

function originOf(frame: WebFrameMain | null | undefined): string | null {
  if (frame === null || frame === undefined) return null
  try {
    return frame.origin
  } catch {
    // Read after the frame went away.
    return null
  }
}

function isTopOf(contents: WebContents, frame: WebFrameMain | null): boolean {
  if (frame === null) return false
  try {
    return frame === contents.mainFrame
  } catch {
    return false
  }
}

/** The `will-frame-navigate` half: armed on every web contents, in `index.ts`. */
export function guardPluginFrames(contents: WebContents, framesPlugins: (contentsId: number) => boolean): void {
  contents.on('will-frame-navigate', (details) => {
    if (details.isMainFrame) return
    const initiator = details.initiator ?? null
    const allowed = pluginNavigationAllowed({
      target: details.url,
      frameOrigin: originOf(details.frame),
      initiatorOrigin: originOf(initiator),
      initiatorIsDesktop: isTopOf(contents, initiator),
      framesPlugins: framesPlugins(contents.id)
    })
    if (!allowed) details.preventDefault()
  })
}

export interface PluginPermissionsDeps {
  /** The address of the page Floti's window shows. */
  ownPage: string
  /** Asks this OS for the microphone, where it asks the user once for each app. */
  allowMicrophone: () => Promise<boolean>
}

/** Whether `url` is that of the page at `page`, whatever it is asked with. */
export function isPageAt(page: string, url: string): boolean {
  if (!URL.canParse(url)) return false
  const [own, asked] = [new URL(page), new URL(url)]
  return asked.protocol === own.protocol && asked.host === own.host && asked.pathname === own.pathname
}

/** Whether `origin` is that of the page at `page`: `file:///` for one on disk, as Electron names it. */
export function isOriginOf(page: string, origin: string): boolean {
  const { protocol, host } = new URL(page)
  return origin.replace(/\/$/, '') === `${protocol}//${host}`
}

/** The one permission a plugin page has: writing text to the clipboard, for its Copy buttons. */
const PLUGIN_PERMISSIONS = new Set(['clipboard-sanitized-write'])

/**
 * Permissions, for the session Floti's own pages and the plugin frames share.
 *
 * Electron grants every request when a session has no handler, which is what
 * the desktop's own renderer has always had and keeps: these handlers answer as
 * before for everything that is not a plugin. A plugin frame gets the
 * clipboard write and nothing else - no camera, no notifications, no
 * geolocation, no opening of external URLs. An artifact's page gets nothing.
 *
 * The camera and the microphone are nobody's but one: Floti's own page may
 * listen, for Speech dictation, and only for sound alone. It is told by the frame
 * that asks, never by the web contents, which plugins' and artifacts' frames
 * share with it: the main frame, whose address and every origin given with it
 * are that page's.
 */
export function installPluginPermissions({ ownPage, allowMicrophone }: PluginPermissionsDeps): void {
  const mayListen = (asking: { isMainFrame: boolean; url: string | undefined; origins: readonly (string | undefined)[] }, kinds: readonly string[]): boolean =>
    asking.isMainFrame &&
    asking.url !== undefined &&
    isPageAt(ownPage, asking.url) &&
    asking.origins.every((origin) => origin === undefined || isOriginOf(ownPage, origin)) &&
    kinds.length > 0 &&
    kinds.every((kind) => kind === 'audio')
  const forPage = (url: string | undefined, permission: string): boolean | null => {
    if (artifactOriginOf(url) !== null) return false
    return pluginOriginOf(url) === null ? null : PLUGIN_PERMISSIONS.has(permission)
  }
  session.defaultSession.setPermissionRequestHandler((_contents, permission, callback, details) => {
    if (permission === 'media') {
      const { isMainFrame, requestingUrl, securityOrigin, mediaTypes = [] } = details as MediaAccessPermissionRequest
      if (!mayListen({ isMainFrame, url: requestingUrl, origins: [securityOrigin] }, mediaTypes)) return callback(false)
      void allowMicrophone().then(callback, () => callback(false))
      return
    }
    callback(forPage(details.requestingUrl, permission) ?? true)
  })
  session.defaultSession.setPermissionCheckHandler((_contents, permission, requestingOrigin, details) => {
    if (permission === 'media') {
      const { isMainFrame, requestingUrl, securityOrigin, embeddingOrigin, mediaType = 'unknown' } = details
      return mayListen({ isMainFrame, url: requestingUrl, origins: [requestingOrigin, securityOrigin, embeddingOrigin] }, [mediaType])
    }
    const url = details.requestingUrl ?? (requestingOrigin === '' ? undefined : `${requestingOrigin}/`)
    return forPage(url, permission) ?? true
  })
}
