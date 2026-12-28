import { expect, it } from 'vitest'
import type { SessionRecord } from '@floti/core/types'
import { sessionMenu } from '../sessionMenu'
import { rowMenu, type RowFacts } from './rowMenu'

const session = (status: 'running' | 'exited') => ({ id: 1, status, backend: 'claude-code' }) as SessionRecord
const labels = (facts: Partial<RowFacts>) =>
  rowMenu({ kind: 'agent', record: undefined, servers: [], canStandBeside: false, canResume: false, ...facts }).flatMap((entry) =>
    entry.kind === 'item' ? [entry.label] : []
  )

it('has what a running session’s panel does after what its row does', () => {
  const record = session('running')
  const entries = rowMenu({ kind: 'agent', record, servers: [], canStandBeside: true, canResume: false })
  expect(entries.slice(3)).toEqual(sessionMenu(record, []))
  expect(labels({ record, canStandBeside: true }).slice(0, 3)).toEqual(['Open', 'Open beside', 'Rename'])
})

it('takes a session out of the group its row stands under', () => {
  expect(labels({ record: session('running'), inGroup: true }).slice(0, 3)).toEqual(['Open', 'Rename', 'Take out of group'])
  expect(labels({ record: session('running') })).not.toContain('Take out of group')
})

it('offers what has ended to resume where it can be, and to close', () => {
  expect(labels({ record: session('exited'), canResume: true })).toEqual(['Open', 'Rename', 'Resume', 'Details', 'Close'])
  expect(labels({ record: session('exited') })).toEqual(['Open', 'Rename', 'Details', 'Close'])
})

it('ends a terminal, closes another panel, and has the Details of what runs outside Floti', () => {
  expect(labels({ kind: 'terminal' })).toEqual(['Open', 'End terminal'])
  expect(labels({ kind: 'panel' })).toEqual(['Open', 'Close'])
  expect(labels({})).toEqual(['Details'])
})
