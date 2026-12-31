import { describe, expect, it } from 'vitest'
import type { LaunchSessionRequest } from '../ipc'
import { installedBackends, launchAgentsFromHost, launchRequestToHost } from './launch'
import type * as P from './protocol'

const request: LaunchSessionRequest = {
  cwd: 'C:\\work\\api',
  profileId: null,
  permissionMode: null,
  resume: null,
  cols: 80,
  rows: 24
}

function descriptor(id: string, name: string, features: P.BackendFeature[]): P.BackendDescriptor {
  return {
    id,
    name,
    features,
    workspace: { instructionFiles: [], parts: [] } as unknown as P.WorkspaceSupport,
    models: [],
    efforts: [],
    modelEfforts: {},
    auto: false,
    sandboxRunsWorkspaceActions: false,
    resumeCommand: null,
    localModels: false
  }
}

function summary(name: string, patch: Partial<P.AgentSummary> = {}): P.AgentSummary {
  return {
    name,
    description: `${name} does its work.`,
    file: `${name}.md`,
    hash: 'ab12',
    backends: ['claude-code'],
    worktree: false,
    canStart: false,
    unusedLines: [],
    fields: {
      description: `${name} does its work.`,
      profile: null,
      backends: [],
      models: {},
      efforts: {},
      permission: null,
      worktree: false,
      canStart: false,
      allowedTools: [],
      disallowedTools: [],
      command: null,
      submit: null,
      stop: null
    },
    cannotRun: null,
    ...patch
  }
}

describe('launchRequestToHost', () => {
  it('sends a session started as no agent with no backend, for the host’s order, and leaves out what a launcher before agents never said', () => {
    const sent = launchRequestToHost(request)
    expect(sent.backend).toBeNull()
    expect(sent).not.toHaveProperty('agent')
    expect(sent).not.toHaveProperty('chosen')
    expect(sent.projectPath).toBeNull()
    expect(sent.name).toBeNull()
  })

  it('leaves the backend to the agent unless one was chosen, and carries the agent and what was chosen', () => {
    const chosen = { model: 'opus', effort: null }
    expect(launchRequestToHost({ ...request, agent: 'research-lead', chosen })).toMatchObject({
      backend: null,
      agent: 'research-lead',
      chosen
    })
    expect(launchRequestToHost({ ...request, agent: 'research-lead', backend: 'other-agent' }).backend).toBe(
      'other-agent'
    )
  })
})

describe('launchAgentsFromHost', () => {
  const backends = [
    descriptor('shell', 'Shell', ['run']),
    descriptor('claude-code', 'Claude Code', ['run', 'status', 'resume'])
  ]

  it('offers no built-in default, keeps a default.md and a shipped agent with no file, and takes the fields', () => {
    const listing: P.AgentsListing = {
      folder: 'C:\\Users\\someone\\.config\\floti\\agents',
      readOnly: null,
      agents: [
        summary('default', { file: null, hash: null }),
        summary('lead', {
          file: null,
          hash: null,
          fields: {
            ...summary('lead').fields,
            models: { 'claude-code': 'opus' },
            efforts: { 'claude-code': 'high' },
            permission: 'plan',
            disallowedTools: ['Edit']
          }
        }),
        summary('docs-writer', { backends: [], cannotRun: 'Runs only on codex, which this host does not have.' })
      ],
      bad: [
        {
          name: 'typo',
          file: 'typo.md',
          hash: 'cd34',
          problems: [
            { field: 'worktree', line: 3, message: 'worktree must be yes or no' },
            { field: null, line: null, message: 'no body' }
          ]
        }
      ],
      shipped: []
    }
    const agents = launchAgentsFromHost(listing, backends)
    expect(agents.agents.map((agent) => agent.name)).toEqual(['lead', 'docs-writer'])
    expect(agents.agents[0]).toMatchObject({
      models: { 'claude-code': 'opus' },
      efforts: { 'claude-code': 'high' },
      permission: 'plan',
      disallowedTools: ['Edit'],
      cannotRun: null
    })
    expect(agents.agents[1]?.cannotRun).toBe('Runs only on codex, which this host does not have.')
    expect(agents.bad).toEqual([
      {
        name: 'typo',
        file: 'typo.md',
        problem: 'worktree must be yes or no; no body',
        problems: listing.bad[0]!.problems,
        hash: 'cd34'
      }
    ])
    expect(agents.folder).toBe(listing.folder)
    expect(agents.agents[0]?.hash).toBe(listing.agents[0]!.hash)
    expect(agents.backends).toEqual([
      { id: 'claude-code', name: 'Claude Code', models: [], efforts: [], auto: false, sandboxRunsWorkspaceActions: false }
    ])

    const written = launchAgentsFromHost(
      { ...listing, agents: [summary('default'), ...listing.agents.slice(1)] },
      backends
    )
    expect(written.agents.map((agent) => agent.name)).toEqual(['default', 'lead', 'docs-writer'])
  })

  it('takes the backend a start that names none runs on, which a host before 4.11 does not name', () => {
    const listing: P.AgentsListing = { folder: 'agents', readOnly: null, agents: [], bad: [], shipped: [] }
    expect(launchAgentsFromHost({ ...listing, startsOn: 'codex' }, backends).startsOn).toBe('codex')
    expect('startsOn' in launchAgentsFromHost(listing, backends)).toBe(false)
    expect('startsOn' in launchAgentsFromHost({ ...listing, startsOn: null }, backends)).toBe(false)
  })

  it('takes a 4.7 host’s backends from the listing, as they are now, with each model’s own levels', () => {
    const fromWelcome = [descriptor('codex', 'Codex', ['run', 'resume'])]
    const now = {
      ...descriptor('codex', 'Codex', ['run', 'resume']),
      models: ['gpt-6.3-astra', 'gpt-6.3-mini'],
      efforts: ['low', 'medium', 'ultra'],
      modelEfforts: { 'gpt-6.3-mini': ['low', 'medium'] }
    }
    const listing: P.AgentsListing = { folder: 'agents', readOnly: null, agents: [], bad: [], shipped: [] }
    expect(launchAgentsFromHost(listing, fromWelcome).backends[0]?.models).toEqual([])
    const listed = launchAgentsFromHost({ ...listing, installed: [now] }, fromWelcome).backends[0]
    expect(listed?.models).toEqual(['gpt-6.3-astra', 'gpt-6.3-mini'])
    expect(listed?.efforts).toEqual(['low', 'medium', 'ultra'])
    expect(listed?.modelEfforts).toEqual({ 'gpt-6.3-mini': ['low', 'medium'] })
  })

  it('takes a newer host’s model providers and favorites, and has none from an older one', () => {
    const now = {
      ...descriptor('pi', 'Pi', ['run', 'resume']),
      models: ['ollama/qwen2.5-coder:7b', 'gemini-pro'],
      modelProviders: { 'gemini-pro': 'Google' },
      favoriteModels: ['gemini-pro']
    }
    const [listed] = installedBackends([now])
    expect(listed?.modelProviders).toEqual({ 'gemini-pro': 'Google' })
    expect(listed?.favoriteModels).toEqual(['gemini-pro'])
    const [older] = installedBackends([descriptor('pi', 'Pi', ['run', 'resume'])])
    expect(older).not.toHaveProperty('modelProviders')
    expect(older).not.toHaveProperty('favoriteModels')
  })

  it('takes which backends a provider is connected in, and none from an older host', () => {
    const now = descriptor('opencode', 'OpenCode', ['run', 'resume'])
    const [listed] = installedBackends([{ ...now, connectsProviders: true }])
    expect(listed?.connectsProviders).toBe(true)
    expect(installedBackends([now])[0]).not.toHaveProperty('connectsProviders')
  })

  it('offers only the agent CLIs setup finds installed, from the listing as a host sends it', () => {
    // A host lists every adapter it has, Claude Code first, installed or not.
    const listing: P.AgentsListing = {
      folder: 'agents',
      readOnly: null,
      agents: [],
      bad: [],
      shipped: [],
      installed: [
        descriptor('claude-code', 'Claude Code', ['run', 'resume']),
        descriptor('codex', 'Codex', ['run', 'resume']),
        descriptor('other-agent', 'Other Agent', ['run', 'resume']),
        descriptor('shell', 'Shell', ['run'])
      ]
    }
    const status = (installed: boolean): P.BackendStatus => ({ installed }) as unknown as P.BackendStatus
    // Claude Code, the default out of the box, is not installed; Other agent
    // has no executable to find, so setup reports nothing for it.
    const setup: P.SetupStatus = { backends: { 'claude-code': status(false), codex: status(true) } }
    const offered = launchAgentsFromHost(listing, [], setup).backends
    expect(offered.map((backend) => backend.id)).toEqual(['codex', 'other-agent'])
    // Where the host cannot say what setup finds, every agent backend stays.
    expect(launchAgentsFromHost(listing, [], null).backends.map((backend) => backend.id)).toEqual([
      'claude-code',
      'codex',
      'other-agent'
    ])

    // A 4.15 host says what it found in the listing, and that alone decides:
    // setup, had it been asked, is not read.
    const found = { ...listing, found: ['codex', 'shell'] }
    expect(launchAgentsFromHost(found, [], setup).backends.map((backend) => backend.id)).toEqual(['codex'])
    expect(launchAgentsFromHost(found, [], null).backends.map((backend) => backend.id)).toEqual(['codex'])
    expect(launchAgentsFromHost({ ...listing, found: [] }, [], null).backends).toEqual([])
  })

  it('counts as agent backends only those that do more than run a command line', () => {
    expect(installedBackends([descriptor('shell', 'Shell', ['run'])])).toEqual([])
  })

  it('carries each backend’s models, effort levels, Auto and sandbox from its descriptor, in the host’s order', () => {
    const other = { ...descriptor('other-agent', 'Other Agent', ['run', 'resume']), models: ['small'], efforts: ['low' as const] }
    const claude = {
      ...descriptor('claude-code', 'Claude Code', ['run', 'resume']),
      models: ['opus', 'sonnet'],
      efforts: ['low' as const, 'max' as const],
      auto: true
    }
    const codex = { ...descriptor('codex', 'Codex', ['run', 'status']), auto: true, sandboxRunsWorkspaceActions: true }
    expect(installedBackends([other, claude, codex])).toEqual([
      {
        id: 'other-agent',
        name: 'Other Agent',
        models: ['small'],
        efforts: ['low'],
        auto: false,
        sandboxRunsWorkspaceActions: false
      },
      {
        id: 'claude-code',
        name: 'Claude Code',
        models: ['opus', 'sonnet'],
        efforts: ['low', 'max'],
        auto: true,
        sandboxRunsWorkspaceActions: false
      },
      { id: 'codex', name: 'Codex', models: [], efforts: [], auto: true, sandboxRunsWorkspaceActions: true }
    ])
  })

  it('carries an agent file’s command line, and none for an agent on an agent backend', () => {
    const watcher = summary('watcher', { backends: ['shell'] })
    watcher.fields.command = 'npm run watch'
    const listed = launchAgentsFromHost(
      { agents: [watcher, summary('lead')], bad: [], folder: '', readOnly: null, shipped: [] } as unknown as P.AgentsListing,
      [descriptor('claude-code', 'Claude Code', ['run', 'resume'])]
    )
    expect(listed.agents.map((agent) => [agent.name, agent.command])).toEqual([
      ['watcher', 'npm run watch'],
      ['lead', null]
    ])
  })
})
