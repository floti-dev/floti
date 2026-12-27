import { describe, expect, it } from 'vitest'
import type { DiffHunk, FileEdit } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { changedAt, countsSpoken, linesOf, pathOf, totalOf, verbOf, within } from './diff'

const file = (more: Partial<FileEdit> = {}): FileEdit => ({
  path: 'src/a.ts',
  change: 'changed',
  added: 2,
  removed: 1,
  hunks: [],
  truncated: false,
  ...more
})
const shown = (...hunks: DiffHunk[]) => linesOf(file({ hunks })).map(({ kind, number, text }) => [kind, number, text])

describe('the lines of a diff', () => {
  it('have the number they have now, and a removed one the number it had', () => {
    expect(shown({ oldStart: 10, newStart: 12, lines: [' a', '-b', '+c', '+d', ' e'] })).toEqual([
      ['place', null, '@@ -10,3 +12,4 @@'],
      ['same', 12, 'a'],
      ['removed', 11, 'b'],
      ['added', 13, 'c'],
      ['added', 14, 'd'],
      ['same', 15, 'e']
    ])
  })

  it('have none where none was recorded, and only a mark between two places', () => {
    expect(shown({ lines: ['-a', '+b'] }, { lines: ['+c'] })).toEqual([
      ['removed', null, 'a'],
      ['added', null, 'b'],
      ['place', null, '@@'],
      ['added', null, 'c']
    ])
    expect(shown({ newStart: 1, lines: ['+a'] })).toEqual([
      ['place', null, '@@ +1,1 @@'],
      ['added', 1, 'a']
    ])
  })

  it('read plainly: tabs as spaces, no line ends, and Git’s own remark apart', () => {
    expect(shown({ lines: ['+\tx\r', '', '\\ No newline at end of file'] })).toEqual([
      ['added', null, '    x'],
      ['same', null, ''],
      ['place', null, '\\ No newline at end of file']
    ])
  })
})

it('shows a path from the session’s folder on, and one outside it whole', () => {
  const cases: [path: string, folder: string | null, shown: string][] = [
    ['C:\\Work\\shop\\src\\a.ts', 'C:\\Work\\shop', 'src\\a.ts'],
    ['c:/work/SHOP/src/a.ts', 'C:\\Work\\shop\\', 'src/a.ts'],
    ['\\\\nas\\Work\\a.ts', '//NAS/work', 'a.ts'],
    ['C:\\Work\\shopping\\a.ts', 'C:\\Work\\shop', 'C:\\Work\\shopping\\a.ts'],
    ['C:\\Work\\shop\\..\\b.ts', 'C:\\Work\\shop', 'C:\\Work\\shop\\..\\b.ts'],
    ['/work/shop/src/a.ts', '/work/shop/', 'src/a.ts'],
    ['/work/Shop/a.ts', '/work/shop', '/work/Shop/a.ts'],
    ['/work/shop', '/work/shop', '/work/shop'],
    ['/etc/hosts', '/', 'etc/hosts'],
    ['src/a.ts', '/work/shop', 'src/a.ts'],
    ['/work/shop/a.ts', null, '/work/shop/a.ts']
  ]
  for (const [path, folder, shown] of cases) expect(within(path, folder), path).toBe(shown)
})

it('says where the first change is in the file as it is now', () => {
  const at = (lines: string[], newStart?: number) => changedAt(file({ hunks: [{ lines, ...(newStart !== undefined && { newStart }) }] }))
  expect(at([' a', ' b', '-c', '+d'], 4)).toBe(6)
  // The whole file taken out.
  expect(at(['-a'], 0)).toBe(1)
  expect(at([' a', '+b'])).toBeNull()
  expect(changedAt(file())).toBeNull()
  expect(changedAt(file({ change: 'added', hunks: [{ newStart: 1, lines: ['+a'] }] }))).toBeNull()
})

describe('the head of an edit', () => {
  it('says what was done in one word, for several files too', () => {
    expect((['added', 'changed', 'deleted', 'moved'] as const).map((change) => verbOf([file({ change })]))).toEqual([
      'Created',
      'Edited',
      'Deleted',
      'Moved'
    ])
    expect(verbOf([file({ change: 'added' }), file({ change: 'added' })])).toBe('Created')
    expect(verbOf([file({ change: 'added' }), file({ change: 'deleted' })])).toBe('Edited')
  })

  it('names where a moved file went, and counts every file', () => {
    expect(pathOf(file({ path: '/w/a.ts', change: 'moved', movedTo: '/w/b.ts' }), '/w')).toBe('a.ts → b.ts')
    expect(totalOf([file(), file({ added: 3, removed: 0 })])).toEqual({ added: 5, removed: 1 })
    expect(countsSpoken({ added: 1, removed: 0 })).toBe('1 line added, 0 lines removed')
  })
})
