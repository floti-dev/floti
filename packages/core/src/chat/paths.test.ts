import { expect, it } from 'vitest'
import { linkedFile, namedFile, splitFiles, wholePath } from './paths'

it('knows a path to a file by its looks, with the line it is given', () => {
  const files: Array<[text: string, path: string, line: number | null]> = [
    ['src/cart/total.ts', 'src/cart/total.ts', null],
    ['src/total.test.ts:12', 'src/total.test.ts', 12],
    ['src/total.ts:12:3', 'src/total.ts', 12],
    ['src/total.ts:12-20', 'src/total.ts', 12],
    ['src/total.ts#L12-L20', 'src/total.ts', 12],
    ['../b.ts', '../b.ts', null],
    ['.github/ci.yml', '.github/ci.yml', null],
    ['app/(auth)/[id]/page.tsx', 'app/(auth)/[id]/page.tsx', null],
    ['/srv/my shop/.env', '/srv/my shop/.env', null],
    ['C:\\my files\\total.ts:4', 'C:\\my files\\total.ts', 4],
    ['C:/shop/total.ts', 'C:/shop/total.ts', null],
    ['\\\\nas\\work\\a.ts', '\\\\nas\\work\\a.ts', null]
  ]
  for (const [text, path, line] of files) expect(namedFile(text), text).toEqual({ path, line })
})

it('takes nothing else for one', () => {
  const others = ['total.ts', 'and/or', 'origin/main', '/api/users', 'src/cart/', 'src/**/*.ts', 'src/{a,b}.ts', '$HOME/a.sh', '%TEMP%\\a.txt', '~/a.ts']
  const more = ['https://example.com/a.html', '//example.com/a.js', 'example.com/a.html', 'git@github.com:a/b.git', 'HEAD:src/a.ts', 'node src/a.ts', '/loop 5m a/b.md']
  const last = ['/bin/node src/a.js --all /x.ts', '1/2.5', 'id]/page.tsx', 'src/..', `${'a/'.repeat(1_000)}b.ts`, '']
  for (const text of [...others, ...more, ...last]) expect(namedFile(text), text).toBeNull()
})

it('takes the address of a link for a file by its name alone, with a line or a heading after it', () => {
  const files: Array<[href: string, path: string, line: number | null]> = [
    ['total.ts', 'total.ts', null],
    ['total.ts:4', 'total.ts', 4],
    ['total.ts#L12-L20', 'total.ts', 12],
    ['./notes.md#the-plan', 'notes.md', null],
    ['../docs/my%20notes.md#the-plan', '../docs/my notes.md', null],
    ['my%20notes.md', 'my notes.md', null],
    ['C:/shop/a%23b.ts', 'C:/shop/a#b.ts', null]
  ]
  for (const [href, path, line] of files) expect(linkedFile(href), href).toEqual({ path, line })
  for (const href of ['#the-plan', 'mailto:a@example.com', 'https://example.com/a.html', '//example.com/a.js', 'javascript:a.b', 'README', '?a=b.c', '%zz', ''])
    expect(linkedFile(href), href).toBeNull()
})

it('finds the files in a text, without the marks round them, and loses none of it', () => {
  const named = (text: string) => splitFiles(text).filter(({ file }) => file).map((stretch) => stretch.text)
  expect(named('See (src/a.ts:3), "lib/b.ts"; then C:\\Work\\c.ts.')).toEqual(['src/a.ts:3', 'lib/b.ts', 'C:\\Work\\c.ts'])
  expect(named('Look at `C:/out side/notes.txt` please, not `cat a/b.ts`')).toEqual(['C:/out side/notes.txt'])
  for (const text of ['See (src/a.ts:3), then\nlib/b.ts.', 'src/a.ts', 'a / b', 'none', ''])
    expect(splitFiles(text).map((stretch) => stretch.text).join('')).toBe(text)
})

it('says a path whole, from the folder on where it is not, in the spelling of its computer', () => {
  const cases: Array<[path: string, folder: string, whole: string]> = [
    ['src/a.ts', 'C:\\Work\\app', 'C:\\Work\\app\\src\\a.ts'],
    ['./src/../b.ts', 'C:\\Work\\app\\', 'C:\\Work\\app\\b.ts'],
    ['C:/Work/app/a.ts', 'C:\\Work\\app', 'C:\\Work\\app\\a.ts'],
    ['/etc/a', 'D:\\Work', 'D:\\etc\\a'],
    ['a.ts', '\\\\nas\\work', '\\\\nas\\work\\a.ts'],
    ['../b.ts', '/work/app', '/work/b.ts'],
    ['/work/odd\\name.ts', '/work', '/work/odd\\name.ts']
  ]
  for (const [path, folder, whole] of cases) expect(wholePath(path, folder), path).toBe(whole)
})
