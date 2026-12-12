import { describe, expect, it } from 'vitest'
import {
  EMPTY_INVENTORY,
  type InstalledBackend,
  type LaunchAgent,
  type LaunchAgents,
  type Profile,
  type Project
} from '@floti/core/types'
import {
  agentOptions,
  agentValuesNote,
  effortsOf,
  modeChoices,
  plainTabNote,
  resolveLaunch,
  runnableAgent,
  sandboxNote,
  worktreePlan,
  type ResolvedLaunch,
  type Touched
} from './launchAgent'

function agent(name: string, patch: Partial<LaunchAgent> = {}): LaunchAgent {
  return {
    name,
    description: `${name} does its work.`,
    file: `${name}.md`,
    hash: null,
    backends: ['claude-code'],
    listedBackends: [],
    models: {},
    efforts: {},
    permission: null,
    profile: null,
    allowedTools: [],
    disallowedTools: [],
    worktree: false,
    canStart: false,
    cannotRun: null,
    command: null,
    ...patch
  }
}

function profile(id: number, name: string, patch: Partial<Profile> = {}): Profile {
  return {
    id,
    name,
    root: 'C:\\work',
    overlays: [],
    access: [],
    models: {},
    efforts: {},
    permissionMode: null,
    agent: null,
    mcp: [],
    openingPrompt: null,
    pinnedOrder: null,
    createdAt: '',
    updatedAt: '',
    ...patch
  }
}

const researchLead = agent('research-lead', {
  models: { 'claude-code': 'opus', 'other-agent': 'small' },
  efforts: { 'claude-code': 'xhigh' },
  permission: 'plan',
  profile: 'studio-docs'
})
const docs = profile(1, 'studio-docs', { models: { 'claude-code': 'haiku' } })
const folders = profile(2, 'orbit', {
  models: { 'claude-code': 'sonnet' },
  efforts: { 'claude-code': 'low' },
  permissionMode: 'auto'
})
/** The default agent CLI as a device that never set it has it. */
const CLAUDE_CODE = 'claude-code'
const CLAUDE: InstalledBackend = {
  id: 'claude-code',
  name: 'Claude Code',
  models: ['opus', 'sonnet', 'haiku', 'fable'],
  efforts: ['low', 'medium', 'high', 'xhigh', 'max'],
  auto: true
}
const OTHER: InstalledBackend = {
  id: 'other-agent',
  name: 'Other Agent',
  models: ['small', 'large'],
  efforts: ['low', 'medium', 'high'],
  auto: false
}

describe('resolveLaunch', () => {
  it('with no agent shows the folder profile’s values and runs on Claude Code where the host has it', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: null,
      installed: [OTHER, CLAUDE],
      profiles: [docs, folders],
      folderProfile: folders,
      touched: {}
    })
    expect(launch).toMatchObject({
      backend: 'claude-code',
      profile: folders,
      model: 'sonnet',
      effort: 'low',
      mode: 'auto',
      fromAgent: []
    })
    expect(launch.backends).toEqual([OTHER, CLAUDE])
  })

  it('takes an agent’s model and effort for its backend, its permission and its profile, and says which are its', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: researchLead,
      installed: [CLAUDE, OTHER],
      profiles: [docs, folders],
      folderProfile: folders,
      touched: {}
    })
    expect(launch).toMatchObject({
      backend: 'claude-code',
      profile: docs,
      model: 'opus',
      effort: 'xhigh',
      mode: 'plan',
      fromAgent: ['model', 'effort', 'permissions', 'profile']
    })
    // The agent narrows the backends to its own.
    expect(launch.backends).toEqual([CLAUDE])
  })

  it('keeps what the person changed, and a profile picked wins over the agent’s', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: researchLead,
      installed: [CLAUDE],
      profiles: [docs, folders],
      folderProfile: folders,
      touched: {
        profile: { id: folders.id },
        effort: { effort: null, backend: 'claude-code' },
        mode: { mode: 'acceptEdits' }
      }
    })
    expect(launch).toMatchObject({ profile: folders, model: 'opus', effort: null, mode: 'acceptEdits' })
    expect(launch.fromAgent).toEqual(['model'])
  })

  it('reads an agent’s model for the backend picked, and the profile’s for that backend where it gives none', () => {
    const lead = agent('lead', { backends: ['claude-code', 'other-agent'], models: { 'Other-Agent': 'small' } })
    const onOther = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: lead,
      installed: [CLAUDE, OTHER],
      profiles: [folders],
      folderProfile: folders,
      touched: { backend: { id: 'other-agent' } }
    })
    // Other Agent has no Auto, so the profile's Auto is not what it starts
    // with, and the profile keeps no effort for it, so its Claude Code
    // effort is not either.
    expect(onOther).toMatchObject({ backend: 'other-agent', model: 'small', effort: null, mode: null })
    const onClaude = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: lead,
      installed: [CLAUDE, OTHER],
      profiles: [folders],
      folderProfile: folders,
      touched: {}
    })
    expect(onClaude).toMatchObject({ backend: 'claude-code', model: 'sonnet' })
  })
})

describe('resolveLaunch keeps each backend’s choices to itself', () => {
  const installed = [CLAUDE, OTHER]
  const both = profile(6, 'both', {
    models: { 'claude-code': 'opus', 'other-agent': 'large' },
    efforts: { 'claude-code': 'max', 'other-agent': 'medium' }
  })
  const launch = (touched: Touched, chosen: Profile = both, resumeBackend: string | null = null): ResolvedLaunch =>
    resolveLaunch({
      defaultBackend: CLAUDE_CODE,
      agent: null,
      installed,
      profiles: [chosen],
      folderProfile: chosen,
      touched,
      resumeBackend
    })

  it('switching the backend shows that backend’s model and effort, and switching back restores the first’s', () => {
    expect(launch({})).toMatchObject({ backend: 'claude-code', model: 'opus', effort: 'max' })
    expect(launch({ backend: { id: 'other-agent' } })).toMatchObject({
      backend: 'other-agent',
      model: 'large',
      effort: 'medium'
    })
    expect(launch({ backend: { id: 'claude-code' } })).toMatchObject({ model: 'opus', effort: 'max' })
  })

  it('a Claude Code profile gives Other Agent its defaults, and an Other Agent profile gives Claude Code none of its', () => {
    expect(launch({ backend: { id: 'other-agent' } }, folders)).toMatchObject({ model: null, effort: null })
    const others = profile(7, 'others', {
      backend: 'other-agent',
      models: { 'other-agent': 'small' },
      efforts: { 'other-agent': 'high' }
    })
    expect(launch({}, others)).toMatchObject({ backend: 'other-agent', model: 'small', effort: 'high' })
    expect(launch({ backend: { id: 'claude-code' } }, others)).toMatchObject({ model: null, effort: null })
  })

  it('a model or effort the person picked holds on the backend it was picked on and no other', () => {
    const touched: Touched = {
      model: { model: 'haiku', backend: 'claude-code' },
      effort: { effort: 'xhigh', backend: 'claude-code' }
    }
    expect(launch(touched)).toMatchObject({ model: 'haiku', effort: 'xhigh' })
    expect(launch({ ...touched, backend: { id: 'other-agent' } })).toMatchObject({ model: 'large', effort: 'medium' })
    // A cleared choice stays cleared on its backend.
    expect(launch({ model: { model: null, backend: 'claude-code' } })).toMatchObject({ model: null, effort: 'max' })
  })

  it('a conversation picked to reopen locks its recorded backend and shows that backend’s choices', () => {
    const resumed = launch({ backend: { id: 'claude-code' } }, both, 'other-agent')
    expect(resumed).toMatchObject({ backend: 'other-agent', model: 'large', effort: 'medium', mode: null })
    expect(resumed.backends).toEqual([OTHER])
    expect(resumed.modes.map((choice) => choice.mode)).not.toContain('auto')
    // A Claude Code profile reopening an Other Agent conversation sends none of its choices.
    expect(launch({}, folders, 'other-agent')).toMatchObject({ backend: 'other-agent', model: null, effort: null })
    // One reopening on Claude Code takes the profile's Claude Code choices.
    expect(launch({ backend: { id: 'other-agent' } }, folders, 'claude-code')).toMatchObject({
      backend: 'claude-code',
      model: 'sonnet',
      effort: 'low',
      mode: 'auto'
    })
  })
})

describe('resolveLaunch with no backends listed', () => {
  it('assumes no backend’s lists: Default and the five modes only, no model, effort or Auto', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed: [], profiles: [], folderProfile: null, touched: {} })
    expect(launch.backend).toBeNull()
    expect(launch.models).toEqual([])
    expect(launch.efforts).toEqual([])
    expect(launch.modes.map((choice) => choice.mode)).toEqual([
      'plan',
      'manual',
      'acceptEdits',
      'dontAsk',
      'bypassPermissions'
    ])
  })

  it('shows a profile’s model as it is sent, and its Auto and effort as Default', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed: [], profiles: [folders], folderProfile: folders, touched: {} })
    expect(launch).toMatchObject({ backend: null, model: 'sonnet', effort: null, mode: null, models: ['sonnet'] })
  })
})

describe('resolveLaunch with two backends installed', () => {
  const installed = [CLAUDE, OTHER]

  it('lists the host’s backends in its order and chooses Claude Code, offering its models, efforts and modes', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed: [OTHER, CLAUDE], profiles: [], folderProfile: null, touched: {} })
    expect(launch.backends.map((each) => each.id)).toEqual(['other-agent', 'claude-code'])
    expect(launch.backend).toBe('claude-code')
    expect(launch.models).toEqual(['opus', 'sonnet', 'haiku', 'fable'])
    expect(launch.efforts).toEqual(['low', 'medium', 'high', 'xhigh', 'max'])
    expect(launch.modes.map((choice) => choice.label)).toEqual(['Plan', 'Ask', 'Accept edits', 'Don’t ask', 'Bypass', 'Auto'])
  })

  it('offers the backend picked its own lists, and no Auto where its descriptor has none', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: null,
      installed,
      profiles: [],
      folderProfile: null,
      touched: { backend: { id: 'other-agent' } }
    })
    expect(launch.backend).toBe('other-agent')
    expect(launch.models).toEqual(['small', 'large'])
    expect(launch.efforts).toEqual(['low', 'medium', 'high'])
    expect(launch.modes.map((choice) => choice.mode)).toEqual([
      'plan',
      'manual',
      'acceptEdits',
      'dontAsk',
      'bypassPermissions'
    ])
  })

  it('starts a profile on its own backend, and one without a backend on Claude Code', () => {
    const onOther = profile(3, 'other work', {
      backend: 'other-agent',
      models: { 'other-agent': 'large' },
      efforts: { 'other-agent': 'xhigh' }
    })
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed, profiles: [onOther], folderProfile: onOther, touched: {} })
    // An effort level Other Agent lacks is sent as Default.
    expect(launch).toMatchObject({ backend: 'other-agent', model: 'large', effort: null })
    const plain = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed, profiles: [folders], folderProfile: folders, touched: {} })
    expect(plain).toMatchObject({ backend: 'claude-code', model: 'sonnet', effort: 'low', mode: 'auto' })
  })

  it('starts a profile naming a backend not installed on the launcher’s default', () => {
    const gone = profile(4, 'gone', { backend: 'retired-agent' })
    expect(resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: null, installed, profiles: [gone], folderProfile: gone, touched: {} }).backend).toBe(
      'claude-code'
    )
  })

  it('chooses the default agent CLI, when it is not Claude Code, over the host’s first', () => {
    const launch = resolveLaunch({ defaultBackend: 'other-agent', agent: null, installed, profiles: [], folderProfile: null, touched: {} })
    expect(launch.backend).toBe('other-agent')
    expect(launch.models).toEqual(['small', 'large'])
  })

  it('puts the person’s pick and the profile’s backend before the default', () => {
    const onClaude = profile(5, 'claude work', { backend: 'claude-code' })
    const picked = resolveLaunch({
      defaultBackend: 'other-agent',
      agent: null,
      installed,
      profiles: [],
      folderProfile: null,
      touched: { backend: { id: 'claude-code' } }
    })
    expect(picked.backend).toBe('claude-code')
    const profiled = resolveLaunch({
      defaultBackend: 'other-agent',
      agent: null,
      installed,
      profiles: [onClaude],
      folderProfile: onClaude,
      touched: {}
    })
    expect(profiled.backend).toBe('claude-code')
  })

  it('falls through a default the host does not have to the first backend it offers', () => {
    const launch = resolveLaunch({ defaultBackend: 'retired-agent', agent: null, installed: [OTHER, CLAUDE], profiles: [], folderProfile: null, touched: {} })
    expect(launch.backend).toBe('other-agent')
    const gone = profile(4, 'gone', { backend: 'retired-agent' })
    expect(
      resolveLaunch({ defaultBackend: 'other-agent', agent: null, installed, profiles: [gone], folderProfile: gone, touched: {} }).backend
    ).toBe('other-agent')
  })

  it('leaves the default out of an agent’s launch: it runs on the agent’s first backend', () => {
    const both = agent('both', { backends: ['claude-code', 'other-agent'] })
    const launch = resolveLaunch({ defaultBackend: 'other-agent', agent: both, installed, profiles: [], folderProfile: null, touched: {} })
    expect(launch.backend).toBe('claude-code')
  })

  it('keeps a model the backend does not list, added to the list', () => {
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE,
      agent: null,
      installed,
      profiles: [],
      folderProfile: null,
      touched: { backend: { id: 'other-agent' }, model: { model: 'custom-7', backend: 'other-agent' } }
    })
    expect(launch.model).toBe('custom-7')
    expect(launch.models).toEqual(['small', 'large', 'custom-7'])
  })

  it('runs an agent with a command line as a plain tab, with nothing to choose', () => {
    const watcher = agent('watcher', { command: 'npm run watch', backends: ['shell'], profile: 'orbit' })
    const launch = resolveLaunch({ defaultBackend: CLAUDE_CODE, agent: watcher, installed, profiles: [folders], folderProfile: folders, touched: {} })
    expect(launch).toEqual({
      backend: 'shell',
      backends: [],
      profile: null,
      model: null,
      effort: null,
      mode: null,
      fromAgent: [],
      models: [],
      efforts: [],
      modes: [],
      command: 'npm run watch'
    })
    expect(plainTabNote('watcher')).toBe(
      'watcher runs its command line as a plain tab: no tools, rules, history or workspace parts.'
    )
  })
})

describe('modeChoices', () => {
  it('offers the five modes, then Auto only for a backend that has it', () => {
    expect(modeChoices(OTHER)).toHaveLength(5)
    expect(modeChoices(CLAUDE).at(-1)).toEqual({ mode: 'auto', label: 'Auto' })
    expect(modeChoices(null)).toHaveLength(5)
  })
})

describe('effortsOf', () => {
  const codex = {
    id: 'codex',
    name: 'Codex',
    models: ['gpt-6.3-astra', 'gpt-6.3-mini'],
    efforts: ['low', 'medium', 'high', 'ultra', 'persistent'],
    modelEfforts: { 'gpt-6.3-mini': ['low', 'medium'] },
    auto: true
  }

  it('is the model’s own levels where the backend names them, the backend’s otherwise, and none with no backend', () => {
    expect(effortsOf(codex, 'gpt-6.3-mini')).toEqual(['low', 'medium'])
    expect(effortsOf(codex, ' gpt-6.3-mini ')).toEqual(['low', 'medium'])
    expect(effortsOf(codex, 'gpt-6.3-astra')).toEqual(codex.efforts)
    expect(effortsOf(codex, null)).toEqual(codex.efforts)
    const { modelEfforts: _unnamed, ...withoutModels } = codex
    expect(effortsOf(withoutModels, 'gpt-6.3-mini')).toEqual(codex.efforts)
    expect(effortsOf(null, 'gpt-6.3-mini')).toEqual([])
  })
})

describe('sandboxNote', () => {
  const codex = { id: 'codex', name: 'Codex', models: [], efforts: [], auto: true, sandboxRunsWorkspaceActions: true }

  it('says in Ask and Accept edits that what stays in the workspace runs unasked', () => {
    expect(sandboxNote(codex, 'manual')).toBe(
      'In Ask, Codex runs commands and edits inside the workspace without asking; it asks before anything leaves it.'
    )
    expect(sandboxNote(codex, 'acceptEdits')).toBe(
      'In Accept edits, Codex runs commands and edits inside the workspace without asking; it asks before anything leaves it.'
    )
  })

  it('says in Don’t ask that what stays in the workspace runs and what leaves it is refused', () => {
    expect(sandboxNote(codex, 'dontAsk')).toBe(
      'In Don’t ask, Codex runs commands and edits inside the workspace without asking; anything that leaves it is refused.'
    )
  })

  it('says nothing in the other modes, or for a backend that asks about each action', () => {
    for (const mode of ['plan', 'bypassPermissions', 'auto', null] as const) {
      expect(sandboxNote(codex, mode)).toBeNull()
    }
    const asks = { ...codex, sandboxRunsWorkspaceActions: false }
    expect(sandboxNote(asks, 'manual')).toBeNull()
    expect(sandboxNote({ id: 'claude-code', name: 'Claude Code', models: [], efforts: [], auto: true }, 'manual')).toBeNull()
    expect(sandboxNote(null, 'manual')).toBeNull()
  })
})

describe('agentValuesNote', () => {
  it('names whose the values are, and says nothing when the agent set none', () => {
    expect(agentValuesNote('research-lead', ['model', 'effort', 'permissions', 'profile'])).toBe(
      "Model, effort, permissions and profile are research-lead's. Change any of them before starting."
    )
    expect(agentValuesNote('worker', ['permissions'])).toBe("Permissions are worker's. Change them before starting.")
    expect(agentValuesNote('scout', ['model'])).toBe("Model is scout's. Change it before starting.")
    expect(agentValuesNote('plain', [])).toBeNull()
  })
})

describe('worktreePlan', () => {
  const repo: Project = {
    path: 'C:\\work\\orbit-api',
    name: 'orbit-api',
    kind: 'repo',
    workspacePath: null,
    hasClaudeDir: false,
    inventory: EMPTY_INVENTORY,
    git: { branch: 'main', detached: false, dirty: 0, ahead: 0, behind: 0 }
  }
  const worker = agent('worker', { worktree: true })

  it('names the worktree after the session, on its agent branch, cut from the folder’s branch', () => {
    expect(worktreePlan(worker, repo, 'orbit api!', '~\\orbit-api')).toEqual({
      kind: 'made',
      folder: 'C:\\work\\orbit-api\\.floti\\worktrees\\orbit-api',
      branch: 'agent/orbit-api',
      from: 'main'
    })
  })

  it('refuses outside a git repository, and is none for an agent that works in the folder itself', () => {
    expect(worktreePlan(worker, { ...repo, git: null }, 'notes', '~\\notes')).toEqual({
      kind: 'refused',
      reason:
        'worker works in a worktree of its own, and ~\\notes is not in a git repository. Pick a folder in one, or No agent.'
    })
    expect(worktreePlan(researchLead, repo, 'orbit-api', '~\\orbit-api')).toBeNull()
    expect(worktreePlan(null, repo, 'orbit-api', '~\\orbit-api')).toBeNull()
  })
})

describe('agentOptions', () => {
  const listing: LaunchAgents = {
    agents: [
      agent('docs-writer', { backends: [], listedBackends: ['codex'] }),
      researchLead,
      agent('picky', { backends: [], cannotRun: 'Claude Code cannot enforce its rule.' })
    ],
    bad: [{ name: 'deploy-check', file: 'deploy-check.md', problem: 'permission must be plan or auto', problems: [], hash: null }],
    backends: [CLAUDE],
    folder: '',
    readOnly: null,
    shipped: []
  }

  it('lists each agent with its description, one no backend here runs disabled with why, then the bad files', () => {
    expect(agentOptions(listing, 'This PC')).toEqual([
      {
        name: 'docs-writer',
        detail: 'Runs only on codex, which This PC does not have.',
        disabled: true,
        bad: false
      },
      { name: 'research-lead', detail: 'research-lead does its work.', disabled: false, bad: false },
      { name: 'picky', detail: 'Claude Code cannot enforce its rule.', disabled: true, bad: false },
      {
        name: 'deploy-check',
        detail: 'Cannot be loaded: permission must be plan or auto',
        disabled: true,
        bad: true
      }
    ])
    expect(agentOptions(null, 'This PC')).toEqual([])
  })

  it('finds only an agent that can run here', () => {
    expect(runnableAgent(listing, 'research-lead')).toBe(researchLead)
    expect(runnableAgent(listing, 'docs-writer')).toBeNull()
    expect(runnableAgent(listing, null)).toBeNull()
  })
})
