import { describe, expect, it } from 'vitest'
import type { TerminalRef } from '@floti/core/types'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import { hasTerminal, openedElsewhere, terminalName, terminalOfRow, terminalRows } from './plainTerminals'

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
const tab: TerminalRef = { kind: 'terminal', id: 1, path: 'C:\\work\\alpha', pterm: 3 }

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
})

it('a saved tab keeps its place until its host says its terminal is not there', () => {
  const has = (terminals: HostTerminals) => hasTerminal(tab, new Map([['local', terminals]]))
  expect(has(on(null))).toBe(true)
  expect(has(on([terminal()]))).toBe(true)
  expect(has(on([]))).toBe(false)
  expect(has(on([terminal({ folder: 'C:\\work\\beta' })]))).toBe(false)
})

it('closing a tab ends what this device opened, and leaves what another did', () => {
  expect(openedElsewhere(terminal(), 'mine')).toBe(false)
  expect(openedElsewhere(terminal({ openedBy: phone }), 'mine')).toBe(true)
  expect(openedElsewhere(terminal({ openedBy: null }), 'mine')).toBe(false)
  expect(openedElsewhere(terminal({ openedBy: { ...phone, phone: false } }), 'mine')).toBe(true)
})
