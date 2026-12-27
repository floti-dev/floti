import { cleanup, render, renderHook } from '@testing-library/react'
import { artifactFrameUrl, ArtifactView, disposeArtifactFrames } from '@floti/ui'
import { EMPTY_LAYOUT, openTab, paneId, type PaneLayout, type PaneRef } from '@floti/core/types'
import { afterEach, expect, it, vi } from 'vitest'
import { useHeldFrames } from './useHeldFrames'

vi.mock('./bridge', () => import('./bridge.testkit'))

const TIMES: PaneRef = { kind: 'artifact', artifact: 'ab12' }
const COSTS: PaneRef = { kind: 'artifact', artifact: 'cd34' }
const layoutOf = (...refs: PaneRef[]): PaneLayout => refs.reduce((layout, ref) => openTab(layout, ref), EMPTY_LAYOUT)

/** Puts an artifact on show and takes it off again, which leaves its frame parked. */
const showOnce = (ref: PaneRef): void =>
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
  const { rerender } = renderHook(({ held }) => useHeldFrames(held), { initialProps: { held: [layoutOf(TIMES), layoutOf(COSTS)] } })
  showOnce(TIMES)
  showOnce(COSTS)
  rerender({ held: [layoutOf(), layoutOf(COSTS)] })
  expect(artifactFrameUrl(paneId(TIMES))).toBeNull()
  expect(artifactFrameUrl(paneId(COSTS))).not.toBeNull()
  expect(document.querySelectorAll('iframe')).toHaveLength(1)
})
