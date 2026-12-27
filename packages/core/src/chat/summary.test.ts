import { expect, it } from 'vitest'
import { fileOf, isPath, runSays } from './summary'

it('tells a path from a command, a pattern and an address', () => {
  for (const path of ['src/cart/total.ts', '/srv/shop/a b/total.ts', 'C:\\shop\\my files\\total.ts', '~/shop/total.ts', '../total.ts'])
    expect(isPath(path), path).toBe(true)
  for (const other of ['pnpm test src/cart', './build.sh --all src/x', '/bin/ls | wc', 'placeOrder', 'https://example.com/a/b', ''])
    expect(isPath(other), other).toBe(false)
})

it('knows the file of a call that reads or writes one, and guesses none', () => {
  const calls: Array<[name: string, summary: string, file: string | null]> = [
    ['Read', 'C:\\shop\\my files\\total.ts', 'C:\\shop\\my files\\total.ts'],
    ['Write', 'src/total.ts', 'src/total.ts'],
    ['Grep', 'src/total.ts', null],
    ['Bash', '/srv/build', null],
    ['WebFetch', 'https://example.com/a/b', null],
    ['Read', '/srv/a/very/long/pa…', null],
    ['Read', '~/total.ts', null],
    ['view', 'src/cart/', null]
  ]
  for (const [name, summary, file] of calls) expect(fileOf({ name, summary }), `${name} ${summary}`).toBe(file)
})

it('says what a run of one kind of call did, and only that tools were used for any other', () => {
  const says = (...names: string[]) => runSays(names.map((name) => ({ name }))).says
  expect([says('Read', 'view'), says('Bash', 'shell'), says('Grep', 'Glob')]).toEqual(['Read 2 files', 'Ran 2 commands', 'Searched 2 times'])
  expect([says('Read', 'Bash'), says('Task', 'Task')]).toEqual(['Used 2 tools', 'Used 2 tools'])
  expect(runSays([{ name: 'Read' }, { name: 'Bash' }]).glyph).toBeNull()
})
