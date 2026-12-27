import { expect, it } from 'vitest'
import type { EditChange, FileEdit } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { filesOf } from './work'

const edit = (path: string, change: EditChange, added: number, removed: number, movedTo?: string): FileEdit => ({
  path,
  change,
  added,
  removed,
  hunks: [],
  truncated: true,
  ...(movedTo !== undefined && { movedTo })
})

it('has each file once, the latest changed first, whichever way its path was written', () => {
  const edits = [edit('C:\\work\\src\\a.ts', 'changed', 1, 2), edit('src/b.ts', 'changed', 3, 0), edit('c:/work/SRC/A.ts', 'changed', 4, 1)]
  expect(filesOf(edits, 'C:/work')).toEqual([
    { path: 'SRC/A.ts', added: 5, removed: 3, deleted: false },
    { path: 'src/b.ts', added: 3, removed: 0, deleted: false }
  ])
  const apart = [edit('/work/a.ts', 'changed', 1, 0), edit('/work/A.ts', 'changed', 1, 0)]
  expect(filesOf(apart, '/work')).toHaveLength(2)
})

it('follows a file that moves, and leaves out one that was made and deleted here', () => {
  const edits = [
    edit('/w/old.ts', 'changed', 1, 0),
    edit('/w/old.ts', 'moved', 2, 0, '/w/new.ts'),
    edit('/w/scratch.ts', 'added', 9, 0),
    edit('/w/scratch.ts', 'deleted', 0, 9),
    edit('/w/was.ts', 'deleted', 0, 7)
  ]
  expect(filesOf(edits, '/w')).toEqual([
    { path: 'was.ts', added: 0, removed: 7, deleted: true },
    { path: 'new.ts', added: 3, removed: 0, deleted: false }
  ])
})
