import { expect, it, vi } from 'vitest'
import type { ChangedFile, FileEditsPage, RecordedEdit } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { changedAtPath, FileEdits, withChanges } from './changed'

const file = (path: string, at: number, more: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  name: path,
  added: 1,
  removed: 0,
  deleted: false,
  at,
  ...more
})
const edit = (id: string): RecordedEdit => ({
  id,
  at: 1,
  session: 'lead',
  edit: { path: '/w/a.ts', change: 'changed', added: 1, removed: 0, hunks: [], truncated: false }
})
const page = (ids: string[], earlier?: string, lost = 0): FileEditsPage => ({ edits: ids.map(edit), lost, ...(earlier !== undefined && { earlier }) })
const turn = () => new Promise((resolve) => setImmediate(resolve))

it('puts what changed in its place, the latest first, and drops what is gone', () => {
  const held = { files: [file('c', 3), file('b', 2), file('a', 1)], whole: false }
  const now = withChanges(held, { files: [file('a', 4), file('d', 2)], gone: ['c'], whole: true })
  expect(now.files.map(({ path, at }) => [path, at])).toEqual([['a', 4], ['d', 2], ['b', 2]])
  expect(now.whole).toBe(true)
})

it('finds a file by its path in the project or in its worktree, as its system compares them', () => {
  const files = [file('C:\\work\\src\\a.ts', 1, { file: 'C:\\work\\.floti\\worktrees\\one\\src\\a.ts' }), file('/w/b.ts', 1)]
  expect(changedAtPath(files, 'c:/work/SRC/a.ts')).toBe(files[0])
  expect(changedAtPath(files, 'c:/work/.floti/worktrees/one/src/a.ts')).toBe(files[0])
  expect(changedAtPath(files, '/w/B.ts')).toBeUndefined()
})

it('reads the latest edits, then earlier ones, and keeps both when a new one is made', async () => {
  const ask = vi.fn<(before: string | undefined, limit: number) => Promise<FileEditsPage>>()
  const edits = new FileEdits(ask)
  const ids = () => edits.view.get().edits.map(({ id }) => id)
  expect(edits.view.get().state).toBe('reading')
  ask.mockResolvedValueOnce(page(['4', '3'], '3', 1))
  edits.read()
  await turn()
  expect(edits.view.get()).toMatchObject({ state: 'ready', hasEarlier: true, lost: 1 })
  ask.mockResolvedValueOnce(page(['2', '1'], undefined, 2))
  edits.showEarlier()
  expect(edits.view.get().readsEarlier).toBe(true)
  await turn()
  expect(ask.mock.lastCall?.[0]).toBe('3')
  expect(ids()).toEqual(['4', '3', '2', '1'])
  expect(edits.view.get()).toMatchObject({ hasEarlier: false, readsEarlier: false, lost: 3 })
  ask.mockResolvedValueOnce(page(['5', '4'], '4'))
  edits.read()
  await turn()
  expect(ids()).toEqual(['5', '4', '3', '2', '1'])
  expect(edits.view.get().hasEarlier).toBe(false)
  // More came than a page holds: what is here does not lead to it.
  ask.mockResolvedValueOnce(page(['9', '8'], '8'))
  edits.read()
  await turn()
  expect(ids()).toEqual(['9', '8'])
  expect(edits.view.get().hasEarlier).toBe(true)
})

it('reads once more for what changed while it read, and keeps what it has when a read fails', async () => {
  const ask = vi.fn<(before: string | undefined, limit: number) => Promise<FileEditsPage>>()
  const edits = new FileEdits(ask)
  ask.mockRejectedValueOnce(new Error('Not connected.'))
  edits.read()
  await turn()
  expect(edits.view.get()).toMatchObject({ state: 'failed', trouble: 'Not connected.' })
  ask.mockResolvedValue(page(['1']))
  edits.read()
  edits.read()
  edits.read()
  await turn()
  expect(ask).toHaveBeenCalledTimes(3)
  expect(edits.view.get()).toMatchObject({ state: 'ready', trouble: null })
  ask.mockRejectedValueOnce(new Error('Not connected.'))
  edits.read()
  await turn()
  expect(edits.view.get()).toMatchObject({ state: 'ready', trouble: 'Not connected.' })
  expect(edits.view.get().edits).toHaveLength(1)
})
