import { describe, expect, it, vi } from 'vitest'
import { FakeConnection, reconnectingReach } from '../../../../../test/fake-connection'
import type * as P from '../../../../shared/host/protocol'
import type { RequestChannel, RequestPayload, RequestResult } from '../../../../shared/ipc'
import { createAgentsAdapter } from './agents'
import type { HostAdapter } from './router'

const file = (name: string, text: string): P.AgentFile => ({
  name,
  file: `${name}.md`,
  inFolder: true,
  text,
  hash: `hash-of-${text.length}`,
  values: [],
  fields: null,
  body: '',
  problems: [
    { field: 'effort', line: 4, message: 'effort for claude-code must be low', backend: 'claude-code' },
    { field: 'worktree', line: 5, message: 'worktree must be yes or no' }
  ],
  unusedLines: []
})

const descriptor = (id: string, name: string): P.BackendDescriptor =>
  ({
    id,
    name,
    features: ['run', 'resume'],
    models: [],
    efforts: [],
    modelEfforts: {},
    auto: false,
    sandboxRunsWorkspaceActions: false,
    resumeCommand: null
  }) as unknown as P.BackendDescriptor

/** Every answer already given has been taken in: the fake connection answers at once. */
const settled = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

const change = (patch: Partial<P.AgentChange> = {}): P.AgentChange => ({
  changed: true,
  file: null,
  refusal: null,
  problems: [],
  conflict: null,
  ...patch
})

function call<C extends RequestChannel>(adapter: HostAdapter, channel: C, payload: RequestPayload<C>): Promise<RequestResult<C>> {
  const route = adapter.requests?.[channel] as unknown as (p: RequestPayload<C>) => Promise<RequestResult<C>>
  return route(payload)
}

describe('the agents adapter', () => {
  it('reads, writes, deletes, restores and adds on the host it reaches', async () => {
    const connection = new FakeConnection()
      .answer('agents:read', ({ name }) => file(name, '---\n---\n'))
      .answer('agents:write', () =>
        change({ changed: false, refusal: 'It changed.', conflict: { onDiskHash: 'h2', onDiskText: 'now' } })
      )
      .answer('agents:delete', () => change())
      .answer('agents:restore', ({ name }) => change({ file: file(name, 'back') }))
      .answer('agents:addShipped', () => change())
    const adapter = createAgentsAdapter(reconnectingReach(connection))

    const read = await call(adapter, 'agents:read', { name: 'lead' })
    expect(read).toEqual({
      name: 'lead',
      file: 'lead.md',
      text: '---\n---\n',
      hash: 'hash-of-8',
      problems: [
        { field: 'effort', line: 4, message: 'effort for claude-code must be low', backend: 'claude-code' },
        { field: 'worktree', line: 5, message: 'worktree must be yes or no' }
      ]
    })
    expect(read.problems[1]).not.toHaveProperty('backend')
    const written = await call(adapter, 'agents:write', {
      name: 'issue-triage',
      text: 'x',
      expectedHash: 'h1',
      renameFrom: 'triage'
    })
    expect(written.conflict).toEqual({ onDiskHash: 'h2', onDiskText: 'now' })
    expect(connection.payloads('agents:write')).toEqual([
      { name: 'issue-triage', text: 'x', expectedHash: 'h1', renameFrom: 'triage' }
    ])
    await call(adapter, 'agents:delete', { name: 'triage', expectedHash: 'h1' })
    expect(connection.payloads('agents:delete')).toEqual([{ name: 'triage', expectedHash: 'h1' }])
    expect((await call(adapter, 'agents:restore', { name: 'triage' })).file?.text).toBe('back')
    await call(adapter, 'agents:addShipped', { name: 'reviewer' })
    expect(connection.payloads('agents:addShipped')).toEqual([{ name: 'reviewer' }])
  })

  it('offers the launchers only the agent CLIs setup finds installed, and every one where setup cannot say', async () => {
    const listing: P.AgentsListing = {
      folder: 'agents',
      readOnly: null,
      agents: [],
      bad: [],
      shipped: [],
      installed: [descriptor('claude-code', 'Claude Code'), descriptor('codex', 'Codex')]
    }
    const status = (installed: boolean): P.BackendStatus => ({ installed }) as unknown as P.BackendStatus
    const codexOnly = new FakeConnection()
      .answer('agents:list', () => listing)
      .answer('setup:status', () => ({ backends: { 'claude-code': status(false), codex: status(true) } }))
    const offered = await call(createAgentsAdapter(reconnectingReach(codexOnly)), 'agents:list', undefined)
    expect(offered.backends.map((backend) => backend.id)).toEqual(['codex'])

    const lines: string[] = []
    const unsaid = new FakeConnection()
      .answer('agents:list', () => listing)
      .answer('setup:status', () => {
        throw new Error('no answer')
      })
    const all = await call(createAgentsAdapter(reconnectingReach(unsaid), (line) => lines.push(line)), 'agents:list', undefined)
    expect(all.backends.map((backend) => backend.id)).toEqual(['claude-code', 'codex'])
    expect(lines.join('\n')).toContain('setup:status failed')
  })

  it('lists every program a 4.15 host found while setup:status never answers, and never asks it', async () => {
    const listing: P.AgentsListing = {
      folder: 'agents',
      readOnly: null,
      agents: [],
      bad: [],
      shipped: [],
      installed: [descriptor('claude-code', 'Claude Code'), descriptor('codex', 'Codex'), descriptor('antigravity', 'Antigravity')],
      found: ['claude-code', 'codex', 'antigravity']
    }
    const connection = new FakeConnection()
      .answer('agents:list', () => listing)
      .answer('setup:status', () => new Promise<P.SetupStatus>(() => undefined) as unknown as P.SetupStatus)
    const offered = await call(createAgentsAdapter(reconnectingReach(connection)), 'agents:list', undefined)
    expect(offered.backends.map((backend) => backend.id)).toEqual(['claude-code', 'codex', 'antigravity'])
    expect(connection.payloads('setup:status')).toEqual([])
  })

  it('gives the last listing at once and reads it again behind, telling a launcher when it changed', async () => {
    const listing = (found: string[]): P.AgentsListing => ({
      folder: 'agents',
      readOnly: null,
      agents: [],
      bad: [],
      shipped: [],
      installed: [descriptor('claude-code', 'Claude Code'), descriptor('codex', 'Codex')],
      found
    })
    let answer: () => P.AgentsListing | Promise<P.AgentsListing> = () => listing(['claude-code'])
    const connection = new FakeConnection().answer(
      'agents:list',
      () => answer() as unknown as P.AgentsListing
    )
    const reach = reconnectingReach(connection)
    const adapter = createAgentsAdapter(reach)
    const ids = (agents: { backends: Array<{ id: string }> }): string[] => agents.backends.map((backend) => backend.id)
    expect(ids(await call(adapter, 'agents:list', undefined))).toEqual(['claude-code'])

    // The host now takes its time and has Codex too: the next ask is
    // answered from what was kept, and the read behind it tells the window.
    let release: () => void = () => undefined
    answer = () =>
      new Promise((resolve) => {
        release = () => resolve(listing(['claude-code', 'codex']))
      })
    const heard: string[][] = []
    adapter.events!['agents:changed']!((change) => heard.push(change.names))
    expect(ids(await call(adapter, 'agents:list', undefined))).toEqual(['claude-code'])
    expect(heard).toEqual([])
    release()
    await vi.waitFor(() => expect(heard).toEqual([[]]))

    // An answer like the one kept tells nobody.
    answer = () => listing(['claude-code', 'codex'])
    const asked = connection.payloads('agents:list').length
    expect(ids(await call(adapter, 'agents:list', undefined))).toEqual(['claude-code', 'codex'])
    expect(connection.payloads('agents:list')).toHaveLength(asked + 1)
    await settled()
    expect(heard).toEqual([[]])

    // A change to the agents folder reads it again at once, and a new
    // connection does too.
    answer = () => listing(['codex'])
    connection.push('agents:changed', { names: ['lead'] })
    await vi.waitFor(() => expect(heard).toEqual([[], ['lead'], []]))
    expect(ids(await call(adapter, 'agents:list', undefined))).toEqual(['codex'])
    const second = new FakeConnection().answer('agents:list', () => listing(['claude-code']))
    await reach.reconnect(second)
    await vi.waitFor(() => expect(heard).toEqual([[], ['lead'], [], []]))
    expect(ids(await call(adapter, 'agents:list', undefined))).toEqual(['claude-code'])
  })

  it('subscribes to agents:changed only while the window listens, and again on a new connection', async () => {
    const first = new FakeConnection()
    const reach = reconnectingReach(first)
    const adapter = createAgentsAdapter(reach)
    await reach.connection()
    expect(first.subscriptions.has('agents:changed')).toBe(false)

    const heard: string[][] = []
    const off = adapter.events!['agents:changed']!((change) => heard.push(change.names))
    expect(first.subscriptions.has('agents:changed')).toBe(true)
    first.push('agents:changed', { names: ['lead'] })
    expect(heard).toEqual([['lead']])

    const second = new FakeConnection()
    await reach.reconnect(second)
    second.push('agents:changed', { names: ['worker'] })
    expect(heard).toEqual([['lead'], ['worker']])

    off()
    expect(second.subscriptions.has('agents:changed')).toBe(false)
  })
})
