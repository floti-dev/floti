import { describe, expect, it } from 'vitest'
import { paneId, sessionRef, type TerminalRef } from '@floti/core/types'
import type { PlainTerminal } from '../../../shared/host/protocol'
import type { HostTerminals } from './host/terminals'
import {
  hasTerminal,
  learnStart,
  openedHere,
  tabOfRow,
  terminalAsks,
  terminalName,
  terminalOfRow,
  terminalOfTab,
  terminalRows,
  waitingTerminals
} from './plainTerminals'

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

it('a terminal is called by what runs in it, and by its folder at the prompt', () => {
  expect(terminalName(terminal({ running: ['node.exe'] }), 'alpha')).toBe('node')
  expect(terminalName(terminal({ title: 'npm run dev' }), 'alpha')).toBe('alpha')
  expect(terminalName(undefined, 'alpha')).toBe('alpha')
})

describe('the terminals in the sessions tree', () => {
  const view = { folderName: () => 'alpha', shown: () => 'focused' as const }

  it('are those with a tab here and those with none, naming another device that opened one', () => {
    const rows = terminalRows(on([terminal(), terminal({ id: 4, openedBy: phone, running: ['node'] }), terminal({ id: 5 })], [3, 5]), [tab], view)
    expect(rows.map((row) => [row.id, row.name, row.note, row.shown])).toEqual([
      ['terminal:1', 'alpha', '', 'focused'],
      ['pterm:4', 'node', 'Pixel', null]
    ])
    expect(terminalOfRow('pterm:4')).toBe(4)
    expect(terminalOfRow('terminal:1')).toBeNull()
  })

  it('stand for the tab on their own host, which a press finds', () => {
    const remote: TerminalRef = { ...tab, id: 8, host: 'h-build' }
    const rows = terminalRows(on([terminal()], [3]), [remote], { ...view, shown: (id) => (id === paneId(remote) ? 'focused' : null) })
    expect(rows.map((row) => [row.id, row.shown])).toEqual([[paneId(remote), 'focused']])
    expect(tabOfRow(rows[0]!.id, [tab, remote])).toBe(remote)
    expect(tabOfRow('pterm:4', [tab, remote])).toBeUndefined()
  })

  it('are never taken for a tab’s that had their number before the host started anew', () => {
    const rows = terminalRows(on([terminal({ startedAtMs: 9 })]), [tab], view)
    expect(rows.map((row) => row.id)).toEqual(['pterm:3'])
    expect(rows[0]?.apart).toBe('terminal')
  })
})

it('of a session has no row, and those that share a name are numbered', () => {
  const view = { folderName: () => 'alpha', shown: () => null }
  const list = on([terminal(), terminal({ id: 4 }), terminal({ id: 5 }), terminal({ id: 6, running: ['node'] })])
  const rows = terminalRows(list, [tab], view, [{ ref: tab, maker: sessionRef(1) }])
  expect(rows.map(({ id, name, number }) => [id, name, number])).toEqual([
    ['pterm:4', 'alpha', 1],
    ['pterm:5', 'alpha', 2],
    ['pterm:6', 'node', undefined]
  ])
})

it('of a session asks under that session alone', () => {
  const report = { activity: 'waiting', waitingFor: null, message: null, sinceMs: 0 } as const
  const list = on([terminal({ report, running: ['node'] }), terminal({ id: 4, report })])
  const asks = (session: number) => terminalAsks(list, [tab], [{ ref: tab, maker: sessionRef(1) }], sessionRef(session), () => 'alpha')
  expect(asks(1)).toEqual([{ id: paneId(tab), child: 'node', request: null }])
  expect(asks(2)).toEqual([])
})

describe('what the program in a terminal reports', () => {
  const reporting = (report: Partial<NonNullable<PlainTerminal['report']>>, fields: Partial<PlainTerminal> = {}) =>
    terminal({ report: { activity: 'busy', waitingFor: null, message: null, sinceMs: 0, ...report }, ...fields })
  const working = reporting({ progress: 40 })
  const blocked = { activity: 'waiting', waitingFor: 'permission prompt' } as const

  it('leads to its tab, its project’s page or its row when it needs the user', () => {
    const list = [reporting(blocked), reporting(blocked, { id: 4 }), reporting(blocked, { id: 5 }), { ...working, id: 6 }]
    expect(waitingTerminals(on(list, [3, 4]), [tab]).map(({ id, onPage }) => [id, onPage])).toEqual([
      [paneId(tab), false],
      [paneId({ kind: 'project', path: 'C:\\work\\alpha' }), true],
      ['pterm:5', false]
    ])
    expect(waitingTerminals(undefined, [])).toEqual([])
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
  const all = new Map([['local', on([terminal({ startedAtMs: 9 })], [3])]])
  expect(learnStart(fresh, all, () => false)).toBe(fresh)
  const learnt = learnStart(fresh, all, () => true)
  expect(learnt).toEqual({ ...fresh, startedAtMs: 9 })
  expect(learnStart(learnt, all, () => true)).toBe(learnt)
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
