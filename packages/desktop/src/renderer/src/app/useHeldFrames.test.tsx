import { cleanup, render, renderHook } from '@testing-library/react'
import { artifactFrameUrl, ArtifactView, disposeArtifactFrames } from '@floti/ui'
import { paneId, type PanelRef } from '@floti/core/types'
import { afterEach, expect, it, vi } from 'vitest'
import { useHeldFrames } from './useHeldFrames'

vi.mock('./bridge', () => import('./bridge.testkit'))

const TIMES: PanelRef = { kind: 'artifact', artifact: 'ab12' }
const COSTS: PanelRef = { kind: 'artifact', artifact: 'cd34' }

/** Puts an artifact on show and takes it off again, which leaves its frame parked. */
const showOnce = (ref: PanelRef): void =>
  render(
    <ArtifactView
      title="Page"
      version={1}
      versions={null}
      page={{ phase: 'ready', url: `floti-page://${paneId(ref)}/1/index.html` }}
      frame={paneId(ref)}
      compact={false}
      onVersion={vi.fn()}
      onRetry={vi.fn()}
      onLoaded={vi.fn()}
      asksWhom=""
      onAsk={vi.fn()}
      onDelete={vi.fn()}
    />
  ).unmount()

afterEach(() => {
  cleanup()
  disposeArtifactFrames(() => true)
})

it('keeps the page of an artifact any arrangement holds, and ends it once none does', () => {
  const { rerender } = renderHook(({ held }) => useHeldFrames(held), { initialProps: { held: [TIMES, COSTS] } })
  showOnce(TIMES)
  showOnce(COSTS)
  rerender({ held: [COSTS] })
  expect(artifactFrameUrl(paneId(TIMES))).toBeNull()
  expect(artifactFrameUrl(paneId(COSTS))).not.toBeNull()
  expect(document.querySelectorAll('iframe')).toHaveLength(1)
})
