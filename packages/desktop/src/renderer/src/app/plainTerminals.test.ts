import { describe, expect, it } from 'vitest'
import { paneId, type PaneLayout, type TerminalRef } from '@floti/core/types'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import { hasTerminal, learnStarts, openedHere, tabOfRow, terminalName, terminalOfRow, terminalOfTab, terminalRows } from './plainTerminals'

const terminal = (fields: Partial<PlainTerminal> = {}): PlainTerminal => ({
  id: 3,
  folder: 'C:\\work\\alpha',
  shell: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe',
  title: null,
  running: [],
  startedAtMs: 1,
  openedBy: { fingerprint: 'mine', name: 'Desk', phone: false },
  ...fields
})
const phone = { fingerprint: 'phone', name: 'Pixel', phone: true }
const on = (open: PlainTerminal[] | null, here: number[] = []): HostTerminals => ({ open, here: new Set(here), device: 'mine' })
const tab: TerminalRef = { kind: 'terminal', id: 1, path: 'C:\\work\\alpha', pterm: 3, startedAtMs: 1 }

describe('what a terminal is called', () => {
  it.each<[string, Partial<PlainTerminal>, string]>([
    ['the program’s title', { title: 'notes.md - VIM', running: ['vim.exe'] }, 'notes.md - VIM'],
    ['the command after the shell’s own path', { title: 'C:\\Windows\\system32\\cmd.exe - npm run dev', running: ['node.exe'] }, 'npm run dev'],
    ['the program’s name when the title is the shell’s', { title: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe', running: ['conhost.exe', 'node.exe'] }, 'node'],
    ['the program’s name when the title says where the shell is', { title: 'MINGW64:/c/work', running: ['vim.exe'] }, 'vim'],
    ['the folder at the prompt, whatever title was left behind', { title: 'npm run dev', running: [] }, 'alpha'],
    ['the title where what runs is not known', { title: 'htop', running: null }, 'htop'],
    ['the folder where nothing is known', { running: null }, 'alpha']
  ])('is %s', (_, fields, name) => {
    expect(terminalName(terminal(fields), 'alpha')).toBe(name)
  })
})

describe('the terminals in the sessions tree', () => {
  const view = { folderName: () => 'alpha', shown: () => 'focused' as const }

  it('are those with a tab here and those with none, naming another device that opened one', () => {
    const rows = terminalRows(on([terminal(), terminal({ id: 4, openedBy: phone, running: ['node'] }), terminal({ id: 5 })], [3, 5]), [tab], view)
    expect(rows.map(({ row }) => [row.id, row.label, row.note, row.shown])).toEqual([
      ['terminal:1', 'alpha', '', 'focused'],
      ['pterm:4', 'node', 'Pixel', null]
    ])
    expect(terminalOfRow('pterm:4')).toBe(4)
    expect(terminalOfRow('terminal:1')).toBeNull()
  })

  it('stand for the tab on their own host, which a press finds', () => {
    const remote: TerminalRef = { ...tab, id: 8, host: 'h-build' }
    const rows = terminalRows(on([terminal()], [3]), [remote], { ...view, shown: (id) => (id === paneId(remote) ? 'focused' : null) })
    expect(rows.map(({ row }) => [row.id, row.shown])).toEqual([[paneId(remote), 'focused']])
    expect(tabOfRow(rows[0]!.row.id, [tab, remote])).toBe(remote)
    expect(tabOfRow('pterm:4', [tab, remote])).toBeUndefined()
  })

  it('are never taken for a tab’s that had their number before the host started anew', () => {
    const rows = terminalRows(on([terminal({ startedAtMs: 9 })]), [tab], view)
    expect(rows.map(({ row }) => row.id)).toEqual(['pterm:3'])
  })
})

it('a saved tab keeps its place until its host says its terminal is not there', () => {
  const has = (terminals: HostTerminals) => hasTerminal(tab, new Map([['local', terminals]]))
  expect(has(on(null))).toBe(true)
  expect(has(on([terminal()]))).toBe(true)
  expect(has(on([]))).toBe(false)
  // The same number in the same folder, from after the host started anew or with no start to tell by.
  expect(has(on([terminal({ startedAtMs: 9 })]))).toBe(false)
  expect(has(on([terminal({ startedAtMs: null })]))).toBe(false)
})

it('a tab learns when its terminal started once its shell runs here, and is known by it from then on', () => {
  const { startedAtMs: _, ...fresh } = tab
  const layout: PaneLayout = { root: { group: 1 }, groups: [{ id: 1, tabs: [fresh], activeId: null }], focused: 1, nextId: 2, families: {} }
  const all = new Map([['local', on([terminal({ startedAtMs: 9 })], [3])]])
  expect(learnStarts(layout, all, () => false)).toBe(layout)
  const learnt = learnStarts(layout, all, () => true)
  expect(learnt.groups[0]?.tabs).toEqual([{ ...fresh, startedAtMs: 9 }])
  expect(learnStarts(learnt, all, () => true)).toBe(learnt)
  expect(terminalOfTab(fresh, all)?.id).toBe(3)
  expect(terminalOfTab(tab, all)).toBeUndefined()
})

it('closing a tab ends what this device opened, and leaves what another did', () => {
  expect(openedHere(terminal(), 'mine', false)).toBe(true)
  expect(openedHere(terminal({ openedBy: phone }), 'mine', true)).toBe(false)
  expect(openedHere(terminal({ openedBy: { ...phone, phone: false } }), 'mine', true)).toBe(false)
})

it('closing a tab whose terminal nobody is known to have opened ends it only when this window did', () => {
  expect(openedHere(terminal({ openedBy: null }), 'mine', false)).toBe(false)
  expect(openedHere(undefined, 'mine', false)).toBe(false)
  expect(openedHere(terminal(), null, false)).toBe(false)
  expect(openedHere(terminal({ openedBy: null }), 'mine', true)).toBe(true)
})
