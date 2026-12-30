import { EventEmitter } from 'node:events'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import type { WebContents } from 'electron'

/**
 * The two guards main holds a plugin frame to: a frame on a plugin's origin
 * stays on it, only a desktop page that frames plugins puts one there, and a
 * plugin page gets the clipboard write and no other permission. Floti's own
 * pages and every non-plugin navigation are left as they were.
 */

const handlers = vi.hoisted(() => ({
  request: null as ((contents: unknown, permission: string, callback: (granted: boolean) => void, details: object) => void) | null,
  check: null as ((contents: unknown, permission: string, origin: string, details: object) => boolean) | null
}))

vi.mock('electron', async () => ({
  ...(await import('../../../test/electron')).electronFake(),
  session: {
    defaultSession: {
      setPermissionRequestHandler: (handler: typeof handlers.request) => {
        handlers.request = handler
      },
      setPermissionCheckHandler: (handler: typeof handlers.check) => {
        handlers.check = handler
      }
    }
  }
}))

const { guardPluginFrames, installPluginPermissions, isOriginOf, isPageAt, pluginNavigationAllowed, pluginOriginOf } = await import('./guards')

describe('pluginOriginOf', () => {
  it.each([
    ['floti-plugin://sample/dist/panel.html', 'floti-plugin://sample'],
    ['floti-plugin://sample/', 'floti-plugin://sample'],
    ['floti-plugin://sample.build-box/dist/panel.html', 'floti-plugin://sample.build-box'],
    ['https://example.com/', null],
    ['http://localhost:5173/', null],
    ['floti-content://abc/x.html', null],
    ['', null],
    [null, null],
    [undefined, null]
  ])('%s is %s', (url, origin) => {
    expect(pluginOriginOf(url)).toBe(origin)
  })
})

describe('pluginNavigationAllowed', () => {
  const base = {
    target: 'floti-plugin://sample/dist/other.html',
    frameOrigin: 'floti-plugin://sample',
    initiatorOrigin: 'floti-plugin://sample',
    initiatorIsDesktop: false,
    framesPlugins: true
  }

  it.each([
    ['a plugin frame to its own other page', {}, true],
    ['a plugin frame to another plugin', { target: 'floti-plugin://other/x.html' }, false],
    ['a plugin frame started by another plugin', { initiatorOrigin: 'floti-plugin://other' }, false],
    ['a plugin frame to a website', { target: 'https://example.com/' }, false],
    ['a plugin frame to plain http on this machine', { target: 'http://127.0.0.1:4790/' }, false],
    ['a plugin frame to about:blank', { target: 'about:blank' }, false],
    [
      'Floti putting a fresh frame on a plugin page',
      { frameOrigin: 'http://localhost:5173', initiatorOrigin: 'http://localhost:5173', initiatorIsDesktop: true },
      true
    ],
    [
      'Floti reloading a plugin frame onto another plugin it made it for',
      { target: 'floti-plugin://other/x.html', initiatorIsDesktop: true },
      true
    ],
    [
      'a page that does not frame plugins putting a frame on the scheme',
      { frameOrigin: 'https://example.com', initiatorOrigin: 'https://example.com', initiatorIsDesktop: true, framesPlugins: false },
      false
    ],
    [
      'a frame on another site trying to reach a plugin page itself',
      { frameOrigin: 'https://example.com', initiatorOrigin: 'https://example.com' },
      false
    ],
    [
      'a navigation with nothing to do with plugins',
      { target: 'https://example.com/b', frameOrigin: 'https://example.com', initiatorOrigin: 'https://example.com', framesPlugins: false },
      true
    ],
    ['a frame whose origin could not be read', { frameOrigin: null }, false]
  ])('%s', (_name, patch, allowed) => {
    expect(pluginNavigationAllowed({ ...base, ...patch })).toBe(allowed)
  })
})

describe('the same plugin on two hosts', () => {
  const ours = 'floti-plugin://sample'
  const theirs = 'floti-plugin://sample.build-box'

  it('s19: neither frame can navigate to the other’s origin, and each moves between its own pages', () => {
    const from = (origin: string, target: string): boolean =>
      pluginNavigationAllowed({
        target,
        frameOrigin: origin,
        initiatorOrigin: origin,
        initiatorIsDesktop: false,
        framesPlugins: true
      })
    expect(from(ours, `${theirs}/dist/panel.html`)).toBe(false)
    expect(from(theirs, `${ours}/dist/panel.html`)).toBe(false)
    expect(from(theirs, 'floti-plugin://sample.lab/dist/panel.html')).toBe(false)
    expect(from(ours, `${ours}/dist/other.html`)).toBe(true)
    expect(from(theirs, `${theirs}/dist/other.html`)).toBe(true)
  })

  it('gives build-box’s plugin page the same one permission as This PC’s', () => {
    installPluginPermissions({ ownPage: 'http://localhost:5173/', allowMicrophone: () => Promise.resolve(false) })
    const request = handlers.request!
    for (const origin of [ours, theirs]) {
      const answers: boolean[] = []
      request(null, 'clipboard-sanitized-write', (granted) => answers.push(granted), { requestingUrl: `${origin}/x.html` })
      request(null, 'notifications', (granted) => answers.push(granted), { requestingUrl: `${origin}/x.html` })
      expect(answers).toEqual([true, false])
    }
  })
})

describe('guardPluginFrames', () => {
  interface Navigation {
    url: string
    isMainFrame: boolean
    frame: { origin: string } | null
    initiator?: unknown
    preventDefault: () => void
  }

  function contents(id: number): { contents: WebContents; navigate: (navigation: Omit<Navigation, 'preventDefault'>) => boolean; top: object } {
    const emitter = new EventEmitter()
    const top = { origin: 'http://localhost:5173' }
    const fake = Object.assign(emitter, { id, mainFrame: top }) as unknown as WebContents
    return {
      contents: fake,
      top,
      navigate: (navigation) => {
        let prevented = false
        emitter.emit('will-frame-navigate', {
          ...navigation,
          preventDefault: () => {
            prevented = true
          }
        })
        return prevented
      }
    }
  }

  it('lets Floti frame a plugin page in a page that frames plugins, and stops a plugin frame leaving its origin', () => {
    const page = contents(7)
    guardPluginFrames(page.contents, (id) => id === 7)
    expect(
      page.navigate({ url: 'floti-plugin://sample/a.html', isMainFrame: false, frame: { origin: 'http://localhost:5173' }, initiator: page.top })
    ).toBe(false)
    expect(
      page.navigate({
        url: 'https://example.com/',
        isMainFrame: false,
        frame: { origin: 'floti-plugin://sample' },
        initiator: { origin: 'floti-plugin://sample' }
      })
    ).toBe(true)
  })

  it('refuses a plugin page in any other web contents', () => {
    const view = contents(8)
    guardPluginFrames(view.contents, () => false)
    expect(
      view.navigate({ url: 'floti-plugin://sample/a.html', isMainFrame: false, frame: { origin: 'https://example.com' }, initiator: view.top })
    ).toBe(true)
  })

  it('leaves main-frame navigations to the will-navigate guard', () => {
    const page = contents(9)
    guardPluginFrames(page.contents, () => true)
    expect(page.navigate({ url: 'https://example.com/', isMainFrame: true, frame: null, initiator: null })).toBe(false)
  })

  it('counts a frame that went away as one whose origin is unknown', () => {
    const page = contents(10)
    guardPluginFrames(page.contents, () => true)
    const gone = {
      get origin(): string {
        throw new Error('Render frame was disposed before WebFrameMain could be accessed')
      }
    }
    expect(
      page.navigate({ url: 'floti-plugin://sample/a.html', isMainFrame: false, frame: gone as never, initiator: gone })
    ).toBe(true)
  })
})

describe('installPluginPermissions', () => {
  const page = 'http://localhost:5173/'
  const allowMicrophone = vi.fn(() => Promise.resolve(true))
  beforeAll(() => installPluginPermissions({ ownPage: page, allowMicrophone }))

  const request = (permission: string, requestingUrl: string): boolean => {
    let granted: boolean | null = null
    handlers.request!(null, permission, (answer) => (granted = answer), { requestingUrl, isMainFrame: false })
    return granted!
  }

  it('gives an artifact’s page nothing, asked for or checked', () => {
    for (const permission of ['clipboard-sanitized-write', 'media', 'notifications', 'fullscreen']) {
      expect(request(permission, 'floti-page://aab12/1/index.html')).toBe(false)
    }
    expect(handlers.check!(null, 'media', '', { requestingUrl: 'floti-page://aab12/1/index.html', isMainFrame: false })).toBe(false)
  })

  it('gives a plugin page the clipboard write and nothing else', () => {
    expect(request('clipboard-sanitized-write', 'floti-plugin://sample/a.html')).toBe(true)
    for (const permission of ['media', 'notifications', 'geolocation', 'openExternal', 'clipboard-read', 'fullscreen']) {
      expect(request(permission, 'floti-plugin://sample/a.html')).toBe(false)
    }
  })

  it("answers as before for Floti's own pages", () => {
    expect(request('notifications', 'http://localhost:5173/')).toBe(true)
  })

  it('applies the same rule to permission checks, by URL or by origin', () => {
    expect(handlers.check!(null, 'media', 'floti-plugin://sample', { isMainFrame: false })).toBe(false)
    expect(
      handlers.check!(null, 'clipboard-sanitized-write', '', { requestingUrl: 'floti-plugin://sample/x.html', isMainFrame: false })
    ).toBe(true)
    expect(handlers.check!(null, 'notifications', 'http://localhost:5173', { isMainFrame: true })).toBe(true)
  })

  type Asking = { isMainFrame?: boolean; securityOrigin?: string }
  const media = (requestingUrl: string, mediaTypes?: string[], more: Asking = {}): Promise<boolean> =>
    new Promise((resolve) =>
      handlers.request!(null, 'media', resolve, { requestingUrl, securityOrigin: page, ...(mediaTypes === undefined ? {} : { mediaTypes }), isMainFrame: true, ...more })
    )
  const checked = (requestingUrl: string, mediaType?: string, origin = page, more: Asking & { embeddingOrigin?: string } = {}): boolean =>
    handlers.check!(null, 'media', origin, { requestingUrl, ...(mediaType === undefined ? {} : { mediaType }), isMainFrame: true, ...more })

  it("gives Floti's own page the microphone, and never the camera", async () => {
    expect(await media(`${page}?window=shell`, ['audio'])).toBe(true)
    expect(checked(page, 'audio')).toBe(true)
    for (const types of [['video'], ['audio', 'video'], [], undefined]) expect(await media(page, types), String(types)).toBe(false)
    for (const type of ['video', 'unknown', undefined]) expect(checked(page, type), type).toBe(false)
  })

  it.each([
    'floti-plugin://sample/a.html',
    'floti-page://aab12/1/index.html',
    'https://example.com/',
    'http://localhost:3000/',
    'http://localhost:5173/layer.html',
    'about:blank',
    'about:srcdoc',
    'file:///C:/Users/someone/page.html',
    ''
  ])('refuses %s the microphone', async (url) => {
    allowMicrophone.mockClear()
    expect(await media(url, ['audio'])).toBe(false)
    expect(checked(url, 'audio')).toBe(false)
    expect(allowMicrophone).not.toHaveBeenCalled()
  })

  it('refuses a frame, whatever page is in it', async () => {
    expect(await media(page, ['audio'], { isMainFrame: false })).toBe(false)
    expect(checked(page, 'audio', page, { isMainFrame: false })).toBe(false)
  })

  it.each(['', 'null', 'https://example.com/', 'http://localhost:3000/', 'https://localhost:5173/', 'file:///'])('refuses its page’s address with the origin "%s"', async (origin) => {
    expect(await media(page, ['audio'], { securityOrigin: origin })).toBe(false)
    expect(checked(page, 'audio', origin)).toBe(false)
    expect(checked(page, 'audio', page, { securityOrigin: origin })).toBe(false)
    expect(checked(page, 'audio', page, { embeddingOrigin: origin })).toBe(false)
  })

  it('refuses a check with its origin and no address', () => {
    expect(handlers.check!(null, 'media', 'http://localhost:5173', { isMainFrame: true, mediaType: 'audio' })).toBe(false)
  })

  it('knows the built page’s origin as Electron gives it, and nothing else', () => {
    const built = 'file:///C:/Floti/index.html'
    expect(isOriginOf(built, 'file:///')).toBe(true)
    for (const origin of ['', 'null', 'http://localhost/', 'file://server/']) expect(isOriginOf(built, origin), origin).toBe(false)
  })

  it('refuses a check that names only an origin on disk, which every file there shares', () => {
    expect(isPageAt('file:///C:/Floti/index.html', 'file:///')).toBe(false)
    expect(isPageAt('file:///C:/Floti/index.html', 'file:///C:/Floti/index.html?window=setup')).toBe(true)
  })

  it('refuses it where the system does', async () => {
    allowMicrophone.mockResolvedValueOnce(false)
    expect(await media(page, ['audio'])).toBe(false)
  })
})
