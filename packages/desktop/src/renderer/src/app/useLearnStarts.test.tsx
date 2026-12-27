// @vitest-environment jsdom
import { arrangementOf, panelsOf, type Arrangement, type TerminalRef } from '@floti/core/types'
import { act, cleanup, renderHook } from '@testing-library/react'
import { useCallback, useMemo, useState } from 'react'
import { afterEach, expect, it, vi } from 'vitest'
import type { HostTerminals } from './host/terminals'
import { useLearnStarts } from './useLearnStarts'

vi.mock('./pterms', () => ({ shellRuns: () => true, terminalShellKey: (id: number) => `terminal:${String(id)}` }))

afterEach(cleanup)

const tab: TerminalRef = { kind: 'terminal', id: 1, path: '/work/alpha', pterm: 3 }
const saved = arrangementOf(tab)
const listed: ReadonlyMap<string, HostTerminals> = new Map([
  [
    'local',
    {
      open: [{ id: 3, folder: '/work/alpha', shell: '/bin/bash', title: null, running: [], startedAtMs: 9, openedBy: null }],
      here: new Set([3]),
      device: 'mine'
    }
  ]
])

/** The window's arrangement, a new one at every commit as the panels' is. */
function useWindow(terminals: ReadonlyMap<string, HostTerminals>) {
  const [state, setState] = useState({ layout: saved, commits: 0 })
  const commit = useCallback((op: (current: Arrangement) => Arrangement) => {
    setState(({ layout, commits }) => ({ layout: { ...op(layout) }, commits: commits + 1 }))
  }, [])
  useLearnStarts(useMemo(() => panelsOf(state.layout), [state.layout]), commit, terminals)
  return state
}

it('changes the panels once for what it learns, and not at all when there is nothing to learn', () => {
  const { result, rerender } = renderHook(({ terminals }) => useWindow(terminals), {
    initialProps: { terminals: new Map() as ReadonlyMap<string, HostTerminals> }
  })
  expect(result.current.commits).toBe(0)
  act(() => rerender({ terminals: listed }))
  expect(result.current.commits).toBe(1)
  expect(panelsOf(result.current.layout)).toEqual([{ ...tab, startedAtMs: 9 }])
})
