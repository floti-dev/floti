import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { describe, expect, it, vi } from 'vitest'
import { artifactNavigationAllowed, guardArtifactFrames } from './guards'

const PAGE = 'floti-page://aab12/3/index.html'

describe('artifactNavigationAllowed', () => {
  const own = { target: 'floti-page://aab12/3/other.html', current: PAGE, byTop: false, window: true }

  it.each([
    ['an artifact to a file of its own', {}, true],
    ['an artifact to another artifact', { target: 'floti-page://acd34/1/index.html' }, false],
    ['an artifact to the same one on another host', { target: 'floti-page://aab12.build-box/3/index.html' }, false],
    ['an artifact to a website, with what it holds in the address', { target: 'https://example.com/?q=secret' }, false],
    ['an artifact to a blank page', { target: 'about:blank' }, false],
    ['the window putting an artifact in a fresh frame', { target: PAGE, current: 'about:blank', byTop: true }, true],
    ['a frame of something else reaching for an artifact', { target: PAGE, current: 'https://example.com/' }, false],
    ['a page that is not the window framing an artifact', { target: PAGE, current: 'about:blank', byTop: true, window: false }, false],
    ['a frame whose address could not be read', { target: PAGE, current: null }, false],
    ['a navigation with nothing to do with artifacts', { target: 'https://example.com/b', current: 'https://example.com/a', window: false }, true]
  ])('%s: %s', (_, patch, allowed) => {
    expect(artifactNavigationAllowed({ ...own, ...patch })).toBe(allowed)
  })
})

it('stops a frame’s navigation, and leaves the top page to its own guard', () => {
  const contents = Object.assign(new EventEmitter(), { id: 7, mainFrame: { top: true } })
  guardArtifactFrames(contents as unknown as WebContents, (id) => id === 7)
  const stopped = (details: object): boolean => {
    const preventDefault = vi.fn()
    contents.emit('will-frame-navigate', { isMainFrame: false, frame: { url: PAGE }, initiator: null, preventDefault, ...details })
    return preventDefault.mock.calls.length > 0
  }
  expect(stopped({ url: 'https://example.com/' })).toBe(true)
  expect(stopped({ url: 'floti-page://aab12/3/other.html' })).toBe(false)
  expect(stopped({ url: PAGE, frame: { url: 'about:blank' }, initiator: contents.mainFrame })).toBe(false)
  expect(stopped({ url: 'https://example.com/', isMainFrame: true })).toBe(false)
})

it('lets Floti’s window frame an artifact in a panel’s window, and nothing else there', () => {
  const floti = { url: 'http://localhost:5173/' }
  const contents = Object.assign(new EventEmitter(), { id: 8, mainFrame: { url: 'about:blank' } })
  guardArtifactFrames(contents as unknown as WebContents, (id) => id === 8, (frame) => (frame as unknown) === floti)
  const stopped = (initiator: object | null): boolean => {
    const preventDefault = vi.fn()
    contents.emit('will-frame-navigate', { url: PAGE, isMainFrame: false, frame: { url: 'about:blank' }, initiator, preventDefault })
    return preventDefault.mock.calls.length > 0
  }
  expect(stopped(floti)).toBe(false)
  expect(stopped({ url: 'http://localhost:5173/' })).toBe(true)
  expect(stopped(null)).toBe(true)
})
