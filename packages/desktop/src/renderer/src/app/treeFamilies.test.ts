import { describe, expect, it } from 'vitest'
import type { FamilyMember } from '@floti/core/types'
import type { TreeSession } from '@floti/ui'
import { backendRow, commandRow, commandWord, treeEntries } from './treeFamilies'

/**
 * What the Sessions tree is given for sessions that started sessions: a child's
 * row nested under its parent's whatever folder it runs in, a child whose parent
 * has ended listed on its own and naming it, and where pressing a child goes.
 */

interface Listed extends FamilyMember {
  name: string
  cwd: string
  stopped?: boolean
}

const session = (
  id: number,
  name: string,
  cwd: string,
  extra: Partial<Listed> = {}
): Listed => ({ id, name, cwd, status: 'running', ...extra })

const rowOf = (listed: Listed): TreeSession => ({
  id: `session:${String(listed.id)}`,
  label: listed.name,
  state: 'idle',
  note: '',
  hint: listed.cwd,
  outside: false,
  shown: null
})

const ids = (rows: readonly TreeSession[] | undefined): string[] => (rows ?? []).map((row) => row.id)

describe('backendRow', () => {
  const record = (extra: Record<string, unknown>) => ({ status: 'running', exitCode: null, ...extra })

  it('says a plain tab is one while its program reports nothing, and how it ended once it has', () => {
    expect(backendRow(record({ backend: 'shell' }), 'running')).toEqual({ plain: true, note: 'plain tab' })
    expect(backendRow(record({ backend: 'shell', status: 'exited', exitCode: 2 }), 'failed')).toEqual({
      plain: true,
      note: 'exited 2'
    })
  })

  it('keeps what a plain tab’s program reports, with the plain backend for its mark', () => {
    expect(backendRow(record({ backend: 'shell' }), 'busy')).toEqual({ backend: 'shell' })
  })

  it('gives every agent backend by its id for its mark, and nothing for a command child or a record that does not say', () => {
    expect(backendRow(record({ backend: 'codex' }), 'idle')).toEqual({ backend: 'codex' })
    expect(backendRow(record({ backend: 'claude-code' }), 'idle')).toEqual({ backend: 'claude-code' })
    expect(backendRow(record({ backend: 'shell', command: 'pnpm test' }), 'running')).toBeNull()
    expect(backendRow(record({}), 'idle')).toBeNull()
  })
})

describe('commandRow', () => {
  const record = (extra: Partial<Listed>): Listed =>
    session(3, 'tests', '/work/floti', { parentId: 1, parentName: 'api-refactor', ...extra })

  it('S24: marks a command child with its command and a state of running, ended or failed from its record', () => {
    const command = 'pnpm test'
    expect(commandRow(record({ command, exitCode: null }), 'running')).toEqual({ command: true, state: 'running', note: 'running' })
    expect(commandRow(record({ command, status: 'exited', exitCode: 0 }), 'running')).toEqual({
      command: true,
      state: 'ended',
      note: 'exited 0'
    })
    expect(commandRow(record({ command, status: 'exited', exitCode: 1 }), 'running')).toEqual({
      command: true,
      state: 'failed',
      note: 'exited 1'
    })
    expect(commandRow(record({ command, status: 'exited', exitCode: 130 }), 'running')).toEqual({
      command: true,
      state: 'failed',
      note: 'exited 130'
    })
  })

  it('says what its program reports while it runs, and nothing of it afterwards', () => {
    const command = 'pnpm test'
    expect(commandRow(record({ command }), 'busy', 40)).toEqual({ command: true, state: 'busy', note: 'working 40%' })
    expect(commandRow(record({ command }), 'waiting')).toEqual({ command: true, state: 'waiting', note: 'needs you' })
    expect(commandRow(record({ command, status: 'exited', exitCode: 0 }), 'waiting')).toEqual({
      command: true,
      state: 'ended',
      note: 'exited 0'
    })
  })

  it('S37: gives a code the host wrapped (0xC0000005) as it is, a failed command, never 2147483647', () => {
    const crashed = commandRow(record({ command: 'pnpm test', status: 'exited', exitCode: -1073741819 }), 'running')
    expect(crashed).toEqual({ command: true, state: 'failed', note: 'exited -1073741819' })
    expect(commandWord({ status: 'exited', exitCode: -1073741819 })).toBe('exited -1073741819')
  })

  it('reads a command child the host stopped as stopped, not as the number the system gave it', () => {
    expect(commandRow(record({ command: 'pnpm test', status: 'exited', exitCode: 2147483647, stopped: true }), 'running')).toEqual({
      command: true,
      state: 'ended',
      note: 'stopped'
    })
  })

  it('reads a command child that ended with no code observed as ended, as an agent would be', () => {
    expect(commandRow(record({ command: 'make', status: 'lost', exitCode: null }), 'running')).toEqual({
      command: true,
      state: 'ended',
      note: 'ended'
    })
  })

  it('marks no agent child, and none whose command is empty', () => {
    expect(commandRow(record({}), 'running')).toBeNull()
    expect(commandRow(record({ command: null }), 'running')).toBeNull()
    expect(commandRow(record({ command: '' }), 'running')).toBeNull()
  })

  it('carries the mark into the row a command child is nested as under its parent, ended while its tab is in front', () => {
    const entries = treeEntries(
      [session(1, 'api-refactor', '/work/floti'), record({ command: 'pnpm test', status: 'exited', exitCode: 1 })],
      (listed) => ({ ...rowOf(listed), ...commandRow(listed, 'running') }),
      new Set([3])
    )
    const nested = entries[0]?.row.nested ?? []
    expect(nested).toHaveLength(1)
    expect(nested[0]).toMatchObject({ id: 'session:3', command: true, state: 'failed' })
    expect(entries[0]?.row.command).toBeUndefined()
  })

  it('draws no row for a command child that exited by itself: its parent was told the code', () => {
    const entries = treeEntries(
      [session(1, 'api-refactor', '/work/floti'), record({ command: 'pnpm test', status: 'exited', exitCode: 1 })],
      (listed) => ({ ...rowOf(listed), ...commandRow(listed, 'running') })
    )
    expect(entries.map((entry) => entry.session.id)).toEqual([1])
    expect(entries[0]?.row.nested).toBeUndefined()
  })
})

describe('treeEntries', () => {
  it('lists no session that has exited or was stopped, a kept child included, unless its tab is in front on screen, and keeps a lost one', () => {
    const sessions = [
      session(1, 'api-refactor', 'C:\\work\\floti'),
      session(2, 'mapper', 'C:\\work\\floti', { parentId: 1, parentName: 'api-refactor', status: 'exited', kept: true }),
      session(3, 'docs pass', 'C:\\work\\floti', { status: 'exited', stopped: true }),
      session(4, 'review', 'C:\\work\\floti', { status: 'exited', exitCode: 0 }),
      session(5, 'notes', 'C:\\work\\floti', { status: 'lost' })
    ]

    const away = treeEntries(sessions, rowOf)
    expect(away.map((entry) => entry.session.id)).toEqual([1, 5])
    expect(away[0]?.row.nested).toBeUndefined()

    // Looking at 4 and the kept child 2 when they ended: their rows stay until the user moves away.
    const watching = treeEntries(sessions, rowOf, new Set([2, 4]))
    expect(watching.map((entry) => entry.session.id)).toEqual([1, 4, 5])
    expect(ids(watching[0]?.row.nested)).toEqual(['session:2'])
  })

  it('S18: nests a child under its parent whatever folder either runs in', () => {
    const entries = treeEntries(
      [
        session(1, 'api-refactor', 'C:\\work\\floti'),
        session(2, 'reviewer', 'C:\\work\\trackr', { parentId: 1, parentName: 'api-refactor' }),
        session(3, 'worker', 'C:\\work\\almanac', { parentId: 1, parentName: 'api-refactor' }),
        session(4, 'docs pass', 'C:\\work\\floti')
      ],
      rowOf
    )

    // Two top-level entries, listed by the folder each one runs in; the
    // children are inside the parent's row and not entries of their own.
    expect(entries.map((entry) => [entry.session.id, entry.session.cwd])).toEqual([
      [1, 'C:\\work\\floti'],
      [4, 'C:\\work\\floti']
    ])
    expect(ids(entries[0]?.row.nested)).toEqual(['session:2', 'session:3'])
    expect(entries[0]?.row.parentName).toBeUndefined()
    expect(entries[1]?.row.nested).toBeUndefined()
  })

  it('S18: lists a child whose parent has ended on its own, naming the parent', () => {
    const entries = treeEntries(
      [
        session(1, 'api-refactor', 'C:\\work\\floti', { status: 'exited' }),
        session(2, 'worker', 'C:\\work\\trackr', { parentId: 1, parentName: 'api-refactor' })
      ],
      rowOf,
      new Set([1])
    )
    expect(entries.map((entry) => entry.session.id)).toEqual([1, 2])
    const worker = entries[1]?.row
    expect(worker?.parentName).toBe('api-refactor')
    expect(worker?.nested).toBeUndefined()
    // The ended parent holds nothing.
    expect(entries[0]?.row.nested).toBeUndefined()
  })

  it('S18: lists a child whose parent is not among the sessions it was given on its own', () => {
    const entries = treeEntries(
      [session(2, 'worker', 'C:\\work\\trackr', { parentId: 9, parentName: 'api-refactor' })],
      rowOf
    )
    expect(entries).toHaveLength(1)
    expect(entries[0]?.row.parentName).toBe('api-refactor')
  })

  it('nests a grandchild under the child that started it', () => {
    const entries = treeEntries(
      [
        session(1, 'api-refactor', 'C:\\work\\floti'),
        session(2, 'lead', 'C:\\work\\trackr', { parentId: 1, parentName: 'api-refactor' }),
        session(3, 'helper', 'C:\\work\\almanac', { parentId: 2, parentName: 'lead' })
      ],
      rowOf
    )
    expect(entries).toHaveLength(1)
    const lead = entries[0]?.row.nested?.[0]
    expect(lead?.id).toBe('session:2')
    expect(ids(lead?.nested)).toEqual(['session:3'])
  })

  it('keeps every session when the links loop back on themselves', () => {
    const entries = treeEntries(
      [
        session(1, 'a', 'C:\\work\\floti', { parentId: 2, parentName: 'b' }),
        session(2, 'b', 'C:\\work\\floti', { parentId: 1, parentName: 'a' })
      ],
      rowOf
    )
    expect(entries.map((entry) => entry.session.id).sort()).toEqual([1, 2])
  })
})
