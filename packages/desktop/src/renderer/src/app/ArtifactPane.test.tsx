import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { ArtifactVersion, KeptArtifact } from '@floti/core/types'
import { disposeArtifactFrames } from '@floti/ui'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const { invoke, capture } = vi.hoisted(() => ({ invoke: vi.fn(), capture: vi.fn() }))
vi.mock('./bridge', () => ({ bridgeFor: () => ({ invoke }), desktop: { invoke: capture } }))
const { ArtifactPane } = await import('./ArtifactPane')
const { PICTURE_SETTLE_MS } = await import('./artifactPicture')
const { NEW_SESSION_ROUTE } = await import('./artifacts')

const kept = (version: number): KeptArtifact => ({
  id: 'ab12',
  title: 'Build times',
  summary: '',
  kind: 'html',
  version,
  session: 7,
  sessionTitle: 'CI cache',
  backend: 'codex',
  createdAt: '2026-12-01T10:00:00Z',
  updatedAt: `2026-12-0${String(version)}T10:00:00Z`,
  picture: false
})
/** Which versions the host has a picture of. */
let drawn: number[] = []
let newest = 2

beforeEach(() => {
  vi.useFakeTimers()
  drawn = []
  newest = 2
  capture.mockReset().mockResolvedValue(new Uint8Array([1]))
  invoke.mockReset().mockImplementation((channel: string) => {
    if (channel === 'artifacts:files') return Promise.resolve({ entry: 'index.html', headers: {}, files: [] })
    if (channel !== 'artifacts:versions') return Promise.resolve(null)
    return Promise.resolve(
      Array.from({ length: newest }, (_, at): ArtifactVersion => {
        const number = newest - at
        return { number, kind: 'html', session: 7, sessionTitle: 'CI cache', backend: 'codex', madeAt: '2026-12-01T10:00:00Z', picture: drawn.includes(number) }
      })
    )
  })
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(new DOMRect(100, 80, 700, 900))
})
afterEach(() => {
  cleanup()
  disposeArtifactFrames(() => true)
  vi.useRealTimers()
  vi.restoreAllMocks()
})

const pane = (patch: Partial<Parameters<typeof ArtifactPane>[0]> = {}) => (
  <ArtifactPane
    host="build-box"
    artifact="ab12"
    kept={kept(2)}
    isPublic={false}
    picked={null}
    away={null}
    compact={false}
    onPick={vi.fn()}
    routeOf={() => NEW_SESSION_ROUTE}
    onAsk={vi.fn()}
    {...patch}
  />
)
const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms))
const sources = (): (string | null)[] => screen.queryAllByTitle('Build times').map((frame) => frame.getAttribute('src'))

it('shows the newest version, the next one once it is published, and a picked one until it is let go', async () => {
  const view = render(pane())
  await settle()
  expect(sources()).toEqual(['floti-page://aab12.build-box/2/index.html'])
  newest = 3
  view.rerender(pane({ kept: kept(3) }))
  await settle()
  expect(sources()).toEqual(['floti-page://aab12.build-box/3/index.html'])
  view.rerender(pane({ kept: kept(3), picked: 1 }))
  await settle()
  expect(sources()).toEqual(['floti-page://aab12.build-box/1/index.html'])
})

it('gives the host the picture of a page it has none of, once the page has settled', async () => {
  render(pane())
  await settle()
  fireEvent.load(screen.getByTitle('Build times'))
  expect(capture).not.toHaveBeenCalled()
  await settle(PICTURE_SETTLE_MS)
  // The top of the frame, in a tile's shape.
  expect(capture).toHaveBeenCalledExactlyOnceWith('artifactView:capture', { x: 100, y: 80, width: 700, height: 500 })
  expect(invoke).toHaveBeenCalledWith('artifacts:picture', { artifact: 'ab12', version: 2, draw: new Uint8Array([1]) })
})

it('takes no picture of a version that has one', async () => {
  drawn = [2]
  render(pane())
  await settle()
  fireEvent.load(screen.getByTitle('Build times'))
  await settle(PICTURE_SETTLE_MS)
  expect(capture).not.toHaveBeenCalled()
})

it('says why a page cannot be read, and leaves one that is here while its host is away', async () => {
  const view = render(pane({ kept: undefined, away: 'build-box is not connected.' }))
  await settle()
  expect(screen.getByText('build-box is not connected.')).toBeTruthy()
  expect(invoke).not.toHaveBeenCalled()
  view.rerender(pane())
  await settle()
  view.rerender(pane({ away: 'build-box is not connected.' }))
  await settle()
  expect(sources()).toEqual(['floti-page://aab12.build-box/2/index.html'])
})

it('has its page at once, not loaded again, when it is put on show another time', async () => {
  const view = render(pane())
  await settle()
  const frame = screen.getByTitle('Build times')
  view.unmount()
  expect(frame.closest('[data-frame-parking]')).not.toBeNull()
  render(pane({ away: 'build-box is not connected.' }))
  expect(screen.getByTitle('Build times')).toBe(frame)
  expect(frame.closest('[data-artifact-view]')).not.toBeNull()
})
