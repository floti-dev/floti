import { act, renderHook } from '@testing-library/react'
import { expect, it } from 'vitest'
import { paneId, sessionRef, type PaneRef, type PanelRef } from '@floti/core/types'
import { findChoices, type PickerWindow } from './choices'
import { useRecentPanels } from './useRecentPanels'
import { whereOn } from './where'

const ROOT = 'C:\\work\\floti'
const file = (path: string): PanelRef => ({ kind: 'file', root: ROOT, path: `${ROOT}\\${path.replaceAll('/', '\\')}` })
const session = (id: number, name: string) => ({ ref: sessionRef(id), name, icon: { kind: 'session', backend: 'claude-code' } as const, project: 'floti' })
const window = (more: Partial<PickerWindow> = {}): PickerWindow => ({
  host: 'local',
  sessions: [session(1, 'Payroll'), session(2, 'Notes sync')],
  terminals: [{ id: 'pterm:4', name: 'node', folder: ROOT, apart: 'terminal', state: null, note: '', hint: '', shown: null }],
  artifacts: [{ ref: { kind: 'artifact', artifact: 'a1' }, title: 'Release plan', from: 'Payroll' }],
  pages: [{ id: 3, title: 'Docs', url: 'https://example.com/docs', icon: null }],
  projects: [{ path: ROOT, name: 'floti' }, { path: 'C:\\work\\trackr', name: 'trackr' }],
  project: { path: ROOT, name: 'floti' },
  files: ['src/payments.ts', 'src/app/page.ts', 'README.md', 'docs/plan.md'],
  folder: ROOT,
  recent: [],
  inFocus: null,
  onShow: new Set(),
  folderName: () => 'floti',
  ...more
})
const names = (typed: string, more: Partial<PickerWindow> = {}): string[] => findChoices(typed, window(more)).flatMap(({ items }) => items.map(({ name, kind }) => `${name} · ${kind}`))

it('starts with what was in front last and is not on show, then what can be opened anew', () => {
  const recent: PanelRef[] = [sessionRef(1), file('README.md'), { kind: 'browser', page: 3 }, { kind: 'browser', page: 9 }, { kind: 'terminal', id: 8, path: ROOT }]
  const [last, fresh] = findChoices('', window({ recent, onShow: new Set([paneId(sessionRef(1))]) }))
  // Page 9 and terminal 8 have gone.
  expect(last?.items.map(({ name }) => name)).toEqual(['README.md', 'Docs'])
  expect(fresh?.items.map(({ name, detail }) => [name, detail])).toEqual([['Terminal', 'floti'], ['Session', 'floti'], ['Web page', undefined], ['Files', 'floti']])
})

it('finds every kind by its name', () => {
  expect(names('pay')[0]).toBe('Payroll · Session')
  expect(names('node')).toContain('node · Terminal')
  expect(names('release')).toEqual(['Release plan · Artifact'])
  expect(names('docs')[0]).toBe('Docs · Web page')
  expect(names('trackr')).toEqual(['trackr · Files'])
  expect(names('files')[0]).toBe('Files · ')
  expect(names('readme')).toEqual(['README.md · File'])
})

it('puts a name’s start over a word’s start, that over the middle, and what was in front last over the rest of its kind of fit', () => {
  expect(names('pa').slice(0, 4)).toEqual(['Payroll · Session', 'page.ts · File', 'payments.ts · File', 'Web page · New'])
  expect(names('pa', { recent: [file('src/payments.ts')] })[0]).toBe('payments.ts · File')
  expect(names('plan').slice(0, 2)).toEqual(['plan.md · File', 'Release plan · Artifact'])
  const [found] = findChoices('sync', window())
  expect(found?.items[0]?.hits).toEqual([6, 7, 8, 9])
})

it('leaves out the panel in focus, and has other projects’ trees under the files of this one', () => {
  expect(names('pay', { inFocus: paneId(sessionRef(1)) })[0]).toBe('payments.ts · File')
  const projects = [{ path: 'C:\\work\\readers', name: 'readers' }]
  expect(names('read', { projects })).toEqual(['README.md · File', 'readers · Files'])
})

it('has an address as a row of its own, first where it can be nothing else', () => {
  const first = (typed: string) => findChoices(typed, window())[0]?.items[0]
  expect(first('localhost:3000/app')?.target).toEqual({ to: 'address', url: 'http://localhost:3000/app' })
  expect(first('https://example.com/')?.target).toEqual({ to: 'address', url: 'https://example.com/' })
  expect(first('3000')?.target).toEqual({ to: 'address', url: 'http://localhost:3000/' })
  expect(first('README.md')?.name).toBe('README.md')
})

it('has the file a whole path names, wherever it is', () => {
  const first = (typed: string, more: Partial<PickerWindow> = {}) => findChoices(typed, window(more))[0]?.items.map(({ name, detail, target }) => ({ name, detail, target }))
  expect(first('"C:\\Down loads\\a.txt"')).toEqual([
    { name: 'a.txt', detail: 'C:\\Down loads', target: { to: 'panel', ref: { kind: 'file', root: 'C:\\Down loads', path: 'C:\\Down loads\\a.txt' } } }
  ])
  expect(first('c:/work/floti/src/new.ts')?.[0]?.target).toMatchObject({ ref: { root: ROOT, path: 'c:\\work\\floti\\src\\new.ts' } })
  expect(first('/etc/hosts', { host: 'box', projects: [], folder: null })?.[0]?.target).toEqual({ to: 'panel', ref: { kind: 'file', root: '/etc', path: '/etc/hosts', host: 'box' } })
  expect(first('C:\\')).toEqual([])
})

it('names a file’s project and host in what it opens, and has no row twice', () => {
  const on = window({ host: 'box', project: { path: '/srv/app', name: 'app' }, files: ['src/a.ts'], recent: [{ kind: 'file', root: '/srv/app', path: '/srv/app/src/a.ts', host: 'box' }] })
  const files = findChoices('a.ts', on).flatMap(({ items }) => items.filter(({ kind }) => kind === 'File'))
  expect(files.map(({ target }) => target)).toEqual([{ to: 'panel', ref: { kind: 'file', root: '/srv/app', path: '/srv/app/src/a.ts', host: 'box' } }])
})

it('says a terminal has no folder to open in, and has no files, where the host has no project', () => {
  const [, fresh] = findChoices('', window({ project: null, files: null, folder: null }))
  expect(fresh?.items.map(({ name, unavailable }) => [name, unavailable !== undefined])).toEqual([['Terminal', true], ['Session', false], ['Web page', false]])
})

it('keeps the panels that were in front, the latest first, each once and no page', () => {
  const { result, rerender } = renderHook((front: PaneRef | null) => useRecentPanels(front), { initialProps: sessionRef(1) as PaneRef | null })
  for (const front of [file('a.ts'), { kind: 'artifacts' } as const, null, sessionRef(1)]) act(() => rerender(front))
  expect(result.current.map(paneId)).toEqual([paneId(sessionRef(1)), paneId(file('a.ts'))])
})

const known = [{ path: ROOT, label: 'floti' }]
const where = (more: Partial<Parameters<typeof whereOn>[0]>) => whereOn({ host: 'local', folders: [], home: 'C:\\Users\\me', known, projectName: (path) => path, ...more })

it('opens in the folder in front, and finds the files of one Floti knows', () => {
  const outside = { host: 'local', path: 'D:\\scratch' }
  const inside = { host: 'local', path: `${ROOT}\\packages` }
  expect(where({ folders: [inside] })).toEqual({ folder: inside.path, project: { path: inside.path, name: inside.path } })
  expect(where({ folders: [outside, inside] })).toEqual({ folder: outside.path, project: { path: inside.path, name: inside.path } })
  expect(where({ folders: [outside] }).project).toEqual({ path: ROOT, name: 'floti' })
})

it('has a folder in a group with no panels: the host’s first project, or its home', () => {
  expect(where({ folders: [{ host: 'box', path: '/srv' }] })).toEqual({ folder: ROOT, project: { path: ROOT, name: 'floti' } })
  expect(where({ known: [] })).toEqual({ folder: 'C:\\Users\\me', project: null })
})
