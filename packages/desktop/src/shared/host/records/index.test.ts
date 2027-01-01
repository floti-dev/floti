import { describe, expect, it } from 'vitest'
import { DEFAULT_SETTINGS } from '@floti/core'
import type * as P from '../protocol'
import { historyPageFromHost, historySessionFromHost } from './history'
import {
  activityFromHost,
  agentSetupsFromHost,
  backendPathsWith,
  endedFromHost,
  HOST_SETTING_KEYS,
  HOST_WORKSPACE_KEYS,
  profileDraftToHost,
  profileFromHost,
  sessionFromHost,
  settingsPatchOver,
  settingsWithHost,
  splitSettingsPatch
} from './index'

const hostSettings = (patch: Partial<P.HostSettings> = {}): P.HostSettings => ({
  scanRoots: [],
  pinnedProjects: [],
  firstRunCompletedAt: null,
  backendPaths: {},
  terminalShell: null,
  transcriptArchiveMaxBytes: 1024,
  browserMcp: true,
  browserMcpLocalOnly: false,
  sessionMcp: true,
  desktopMcp: true,
  artifacts: true,
  restoreWithoutAsking: false,
  sessionAgents: true,
  agentChildrenPerParent: 4,
  agentSessionsPerHost: 8,
  agentDepth: 2,
  agentStartsPerParent: 16,
  agentCommandsPerParent: 4,
  defaultBackend: 'claude-code',
  updateCheck: true,
  reachAnywhere: false,
  sharePages: false,
  speech: false,
  speechCleanup: false,
  speechWords: [],
  localModelFolders: [],
  localModelCard: 'automatic',
  localModelMemoryLimit: null,
  localModelProgramFolder: null,
  localModelProgram: null,
  localModelServers: [],
  localModelPreset: null,
  reachSshPort: 22,
  reachRelay: '',
  pushRelay: 'https://push.floti.dev',
  notifyDefault: 'every',
  notifyFromComputer: false,
  ...patch
})

const hostSession = (patch: Partial<P.SessionRecord> = {}): P.SessionRecord => ({
  id: 9,
  name: 'reviewer',
  label: null,
  cwd: '/work/docs',
  branch: null,
  projectPath: null,
  profileId: null,
  argv: [],
  conversationId: null,
  backend: 'claude-code',
  status: 'running',
  startedAt: '2026-11-05T09:00:00.000Z',
  endedAt: null,
  durationMs: null,
  exitCode: null,
  ...patch
})

describe('what a host found of its agents, as the window reads it', () => {
  const status = (patch: Partial<P.BackendStatus> = {}): P.BackendStatus => ({
    installed: true,
    path: '/opt/claude',
    source: 'discovered',
    version: '2.1.300 (Claude Code)',
    semver: '2.1.300',
    tested: true,
    testedRange: { min: '2.1.277', max: '2.2.0' },
    configDir: '/home/me/.claude',
    configDirExists: true,
    signedIn: { state: 'known', value: true },
    signInSignal: '.credentials.json is present',
    error: null,
    ...patch
  })
  const descriptor = (id: string, name: string): P.BackendDescriptor => ({
    id,
    name,
    features: ['run'],
    workspace: { instructionFiles: [], takes: [], cannotTake: [] },
    models: [],
    efforts: [],
    modelEfforts: {},
    auto: false,
    sandboxRunsWorkspaceActions: false,
    resumeCommand: null,
    localModels: false
  })

  it('lists every agent in the order the host names its backends, under its names, and a backend it does not name last', () => {
    const agents = agentSetupsFromHost(
      {
        backends: {
          later: status({ installed: false, path: null, version: null, semver: null, tested: false }),
          'other-agent': status({ signedIn: { state: 'unknown' }, signInSignal: 'it cannot say', configDir: null }),
          'claude-code': status()
        }
      },
      [descriptor('claude-code', 'Claude Code'), descriptor('shell', 'Shell'), descriptor('other-agent', 'Other agent')]
    )
    expect(agents.map((agent) => [agent.id, agent.name])).toEqual([
      ['claude-code', 'Claude Code'],
      ['other-agent', 'Other agent'],
      ['later', 'later']
    ])
    expect(agents[0]).toMatchObject({ installed: true, auth: 'authenticated', path: '/opt/claude', configDir: '/home/me/.claude' })
    expect(agents[1]).toMatchObject({ auth: 'unknown', authSignal: 'it cannot say', configDir: null })
    // Not installed is an answer, listed as such.
    expect(agents[2]).toMatchObject({ installed: false, path: null })
  })

  it('answers an empty list for a host with no agents, which is not a failed read', () => {
    expect(agentSetupsFromHost({ backends: {} }, [descriptor('shell', 'Shell')])).toEqual([])
  })
})

describe('what a session’s agent called it, as the window reads it', () => {
  it('carries the title its agent gave a session, and none for one untitled or from a host before 2.2', () => {
    expect(sessionFromHost(hostSession({ title: 'Fix the login form' }))).toMatchObject({ title: 'Fix the login form' })
    expect(sessionFromHost(hostSession())).not.toHaveProperty('title')
  })

  it('carries what a phone is told of a session, and nothing for a command or from a host before 4.21', () => {
    const notify = { level: 'off', isDefault: false, defaultLevel: 'every' } as const
    expect(sessionFromHost(hostSession({ notify })).notify).toEqual(notify)
    expect(sessionFromHost(hostSession())).not.toHaveProperty('notify')
  })

  const conversation = (patch: Partial<P.HistorySession> = {}): P.HistorySession => ({
    sessionId: '3d1f0c2a-0000-4000-8000-000000000001',
    backend: 'claude-code',
    project: '/work/docs',
    projectName: 'docs',
    promptCount: 2,
    firstAt: 1,
    lastAt: 2,
    firstPrompt: 'fix the login form',
    title: 'fix the login form',
    titleFallback: false,
    label: null,
    transcriptFile: null,
    transcriptBytes: null,
    projectExists: true,
    archive: null,
    archivedMessages: null,
    match: null,
    ...patch
  })

  it('carries the backend that recorded a conversation, and that ran a session', () => {
    expect(historySessionFromHost(conversation({ backend: 'other-agent' })).backend).toBe('other-agent')
    expect(sessionFromHost(hostSession({ backend: 'shell' })).backend).toBe('shell')
  })

  it('carries the title a conversation’s agent gave it in History beside the derived one', () => {
    expect(historySessionFromHost(conversation({ agentTitle: 'Login form' }))).toMatchObject({
      title: 'fix the login form',
      agentTitle: 'Login form'
    })
    expect(historySessionFromHost(conversation())).not.toHaveProperty('agentTitle')
  })

  it('carries a conversation’s family, how it ended and its matching lines, and leaves out what the host did not say', () => {
    const report = { state: 'stuck', text: 'Needs the lock', at: '2026-11-07T09:21:00Z' }
    const line = { uuid: 'm1', at: 5, text: 'the rate limit' }
    expect(
      historySessionFromHost(
        conversation({
          parent: 'lead',
          children: 3,
          branch: 'feat/queue',
          profileId: 4,
          hostSessionId: 41,
          endedBy: 'floti',
          exitCode: 1,
          lastReport: report,
          matches: [line],
          matchCount: 6,
          lastReply: 'Closing it fixes it.'
        })
      )
    ).toMatchObject({
      parent: 'lead',
      children: 3,
      branch: 'feat/queue',
      profileId: 4,
      hostSessionId: 41,
      endedBy: 'floti',
      exitCode: 1,
      lastReport: report,
      matches: [line],
      matchCount: 6,
      lastReply: 'Closing it fixes it.'
    })
    const plain = historySessionFromHost(conversation())
    for (const field of ['parent', 'children', 'branch', 'profileId', 'hostSessionId', 'endedBy', 'exitCode', 'lastReport', 'matches', 'matchCount', 'lastReply']) {
      expect(plain).not.toHaveProperty(field)
    }
  })
})

describe('a history page, as the window reads it', () => {
  it('carries the commands a parent’s sessions ran only when the host says them', () => {
    const page = { sessions: [], total: 0, tookMs: 1 }
    expect(historyPageFromHost(page)).not.toHaveProperty('commands')
    expect(
      historyPageFromHost({
        ...page,
        commands: [
          { command: 'pnpm test', startedAt: 5, running: false, endedBy: 'exited', exitCode: 1 },
          { command: 'pnpm dev', startedAt: 6, running: true }
        ]
      }).commands
    ).toEqual([
      { command: 'pnpm test', startedAt: 5, running: false, endedBy: 'exited', exitCode: 1 },
      { command: 'pnpm dev', startedAt: 6, running: true }
    ])
  })
})

describe('a host session, as the window reads it', () => {
  it('carries a child’s parent, the parent’s name and its agent', () => {
    const record = sessionFromHost(
      hostSession({ parentId: 4, parentName: 'lead', agent: 'reviewer' })
    )
    expect(record).toMatchObject({ id: 9, parentId: 4, parentName: 'lead', agent: 'reviewer' })
  })

  it('carries a session nobody started with neither a parent nor an agent', () => {
    for (const bare of [
      hostSession(),
      hostSession({ parentId: null, parentName: null, agent: null })
    ]) {
      const record = sessionFromHost(bare)
      expect(record).not.toHaveProperty('parentId')
      expect(record).not.toHaveProperty('parentName')
      expect(record).not.toHaveProperty('agent')
    }
  })

  it('keeps an agent the parent’s row outlived, with no parent', () => {
    const record = sessionFromHost(hostSession({ parentId: null, parentName: null, agent: 'reviewer' }))
    expect(record).toMatchObject({ agent: 'reviewer' })
    expect(record).not.toHaveProperty('parentId')
  })

  it('carries a command child’s command and its exit code once it has exited', () => {
    const command = 'pnpm test --filter core'
    const running = sessionFromHost(hostSession({ parentId: 4, parentName: 'lead', command }))
    expect(running).toMatchObject({ command, exitCode: null })
    expect(running).not.toHaveProperty('agent')

    const endedAt = '2026-11-05T09:30:00.000Z'
    expect(
      sessionFromHost(hostSession({ parentId: 4, parentName: 'lead', command, status: 'exited', endedAt, exitCode: 3 }))
    ).toMatchObject({ command, status: 'exited', exitCode: 3 })
  })

  it('carries no command for an agent child, a session nobody started, or a host before it', () => {
    for (const bare of [
      hostSession({ parentId: 4, parentName: 'lead', agent: 'reviewer', command: null }),
      hostSession({ parentId: 4, parentName: 'lead', agent: 'reviewer' }),
      hostSession()
    ]) {
      expect(sessionFromHost(bare)).not.toHaveProperty('command')
    }
  })

  it('carries that the host ended a session, and nothing for one that ended by itself', () => {
    const endedAt = '2026-11-05T09:30:00.000Z'
    expect(sessionFromHost(hostSession({ status: 'exited', endedAt, stopped: true }))).toMatchObject({
      status: 'exited',
      stopped: true
    })
    for (const done of [hostSession({ status: 'exited', endedAt }), hostSession({ status: 'exited', endedAt, stopped: false })]) {
      expect(sessionFromHost(done)).not.toHaveProperty('stopped')
    }
  })

  it('carries how a session ended, and nothing from a host that does not say', () => {
    const endedAt = '2026-11-05T09:30:00.000Z'
    for (const endedBy of ['exited', 'parent', 'person', 'floti'] as const) {
      expect(sessionFromHost(hostSession({ status: 'exited', endedAt, endedBy }))).toMatchObject({ endedBy })
    }
    expect(sessionFromHost(hostSession({ status: 'exited', endedAt, stopped: true }))).not.toHaveProperty('endedBy')
  })

  it('carries that a stopped child is kept under its parent, and nothing from a host that does not say', () => {
    const endedAt = '2026-11-05T09:30:00.000Z'
    const kept = hostSession({ parentId: 4, parentName: 'lead', status: 'exited', endedAt, kept: true })
    expect(sessionFromHost(kept)).toMatchObject({ kept: true })
    const left = hostSession({ parentId: 4, parentName: 'lead', status: 'exited', endedAt })
    expect(sessionFromHost(left)).not.toHaveProperty('kept')
    expect(sessionFromHost({ ...left, kept: false })).not.toHaveProperty('kept')
  })

  it('carries a child’s last report while it has one, and nothing otherwise', () => {
    const lastReport = { state: 'done', text: 'Fixed both bugs.', at: '2026-11-06T10:00:00.000Z' }
    expect(sessionFromHost(hostSession({ parentId: 4, parentName: 'lead', lastReport }))).toMatchObject({
      lastReport
    })
    expect(sessionFromHost(hostSession({ parentId: 4, parentName: 'lead' }))).not.toHaveProperty('lastReport')
  })

  it('carries that a child outlives its parent and the mode it was launched in, and nothing otherwise', () => {
    expect(
      sessionFromHost(hostSession({ parentId: 4, parentName: 'lead', outlive: true, permissionMode: 'plan' }))
    ).toMatchObject({ outlive: true, permissionMode: 'plan' })
    const launchedAs = {
      agentFile: 'C:\\Users\\someone\\.config\\floti\\agents\\lead.md',
      model: 'opus',
      effort: 'high' as const,
      allowedTools: ['Read'],
      disallowedTools: ['Edit'],
      tools: ['floti-agents'],
      worktree: true
    }
    expect(sessionFromHost(hostSession({ launchedAs })).launchedAs).toEqual(launchedAs)
    expect(sessionFromHost(hostSession({}))).not.toHaveProperty('launchedAs')
    for (const plain of [hostSession(), hostSession({ outlive: false })]) {
      expect(sessionFromHost(plain)).not.toHaveProperty('outlive')
      expect(sessionFromHost(plain)).not.toHaveProperty('permissionMode')
    }
  })
})

const hostProfile = (patch: Partial<P.Profile> = {}): P.Profile => ({
  id: 3,
  name: 'hub dev',
  root: '/work/hub',
  overlays: [],
  access: [],
  model: null,
  effort: null,
  models: {},
  efforts: {},
  permissionMode: null,
  agent: null,
  mcp: [],
  openingPrompt: null,
  pinnedOrder: null,
  createdAt: '2026-10-29T09:00:00.000Z',
  updatedAt: '2026-10-29T09:00:00.000Z',
  ...patch
})

describe('how a session the window held running ended, by the host’s word', () => {
  const held = sessionFromHost(
    hostSession({
      id: 4,
      label: 'docs pass',
      parentId: 2,
      parentName: 'lead',
      kept: true,
      lastReport: { state: 'done', text: 'Written', at: '2026-11-05T09:30:00.000Z' }
    })
  )

  it('takes its status, end, duration, exit code and who stopped it from the host, and keeps the rest of the row', () => {
    const ended = endedFromHost(held, {
      id: 4,
      status: 'exited',
      endedAt: '2026-11-05T10:00:00.000Z',
      durationMs: 3_600_000,
      exitCode: null,
      stopped: true,
      endedBy: 'parent'
    })
    expect(ended).toMatchObject({
      id: 4,
      label: 'docs pass',
      parentName: 'lead',
      status: 'exited',
      endedAt: '2026-11-05T10:00:00.000Z',
      durationMs: 3_600_000,
      exitCode: null,
      stopped: true,
      endedBy: 'parent'
    })
    // An end is no longer a kept child's, and a report its turn made is gone with it.
    expect(ended).not.toHaveProperty('kept')
    expect(ended).not.toHaveProperty('lastReport')
  })

  it('says nothing of a stop or who made it where the host says none', () => {
    const ended = endedFromHost(
      { ...held, stopped: true, endedBy: 'person' },
      { id: 4, status: 'exited', endedAt: '2026-11-05T10:00:00.000Z', durationMs: 1, exitCode: 3 }
    )
    expect(ended).toMatchObject({ status: 'exited', exitCode: 3 })
    expect(ended).not.toHaveProperty('stopped')
    expect(ended).not.toHaveProperty('endedBy')
  })
})

describe('a host profile, as the window reads it', () => {
  it('keeps the backend it runs on, and has none where the host names none', () => {
    expect(profileFromHost(hostProfile({ backend: 'other-agent' })).backend).toBe('other-agent')
    expect(profileFromHost(hostProfile())).not.toHaveProperty('backend')
    expect(profileFromHost(hostProfile({ backend: null }))).not.toHaveProperty('backend')
  })

  it('keeps every backend’s model and effort, and reads a host before 4.10’s one value as its backend’s', () => {
    const both = profileFromHost(
      hostProfile({
        model: 'opus',
        effort: 'max',
        models: { 'claude-code': 'opus', codex: 'gpt-6.3' },
        efforts: { 'claude-code': 'max' }
      })
    )
    expect(both).toMatchObject({ models: { 'claude-code': 'opus', codex: 'gpt-6.3' }, efforts: { 'claude-code': 'max' } })
    expect(both).not.toHaveProperty('model')
    const { models: _models, efforts: _efforts, ...older } = hostProfile({ backend: 'codex', model: 'gpt-6.3', effort: 'ultra' })
    expect(profileFromHost(older as P.Profile)).toMatchObject({ models: { codex: 'gpt-6.3' }, efforts: { codex: 'ultra' } })
    const unnamed = profileFromHost({ ...older, backend: null, effort: null } as P.Profile)
    expect(unnamed).toMatchObject({ models: { 'claude-code': 'gpt-6.3' }, efforts: {} })
  })

  it('sends a draft’s every backend’s choices, and its own backend’s as the one a host before 4.10 reads', () => {
    const { id: _id, createdAt: _c, updatedAt: _u, ...draft } = profileFromHost(
      hostProfile({ backend: 'codex', models: { 'claude-code': 'opus', codex: 'gpt-6.3' }, efforts: { codex: 'ultra' } })
    )
    expect(profileDraftToHost(draft)).toMatchObject({
      backend: 'codex',
      model: 'gpt-6.3',
      effort: 'ultra',
      models: { 'claude-code': 'opus', codex: 'gpt-6.3' },
      efforts: { codex: 'ultra' }
    })
    expect(profileDraftToHost({ ...draft, backend: null })).toMatchObject({ model: 'opus', effort: null })
  })

  it('keeps Pi’s options, and sends none as empty ones, which clear what the host holds', () => {
    const pi = { extensions: ['npm:pi-notes'], tools: ['+grep'], models: [] }
    const { id: _id, createdAt: _made, updatedAt: _changed, ...draft } = profileFromHost(hostProfile({ pi }))
    expect(profileDraftToHost(draft).pi).toEqual(pi)
    const { pi: _pi, ...without } = draft
    expect(profileDraftToHost(without).pi).toEqual({ extensions: [], tools: [], models: [] })
    expect(profileFromHost(hostProfile({ pi: null }))).not.toHaveProperty('pi')
  })

  it('keeps the choice to turn the session agents off', () => {
    expect(profileFromHost(hostProfile({ sessionAgents: false })).sessionAgents).toBe(false)
  })

  it('has no choice where the host has none or follows the setting', () => {
    expect(profileFromHost(hostProfile())).not.toHaveProperty('sessionAgents')
    expect(profileFromHost(hostProfile({ sessionAgents: null }))).not.toHaveProperty('sessionAgents')
  })

  it('keeps the choice to run with Remote Control, and has none where the host has it off', () => {
    expect(profileFromHost(hostProfile({ remoteControl: true })).remoteControl).toBe(true)
    expect(profileFromHost(hostProfile())).not.toHaveProperty('remoteControl')
    expect(profileFromHost(hostProfile({ remoteControl: null }))).not.toHaveProperty('remoteControl')
  })
})

describe('a window settings patch, split between the host and Floti', () => {
  it('keeps what quitting does on this device, never in the host', () => {
    const split = splitSettingsPatch({ quitSessions: { local: 'keep' }, scanRoots: ['/work'] })

    expect(split.own).toEqual({ quitSessions: { local: 'keep' } })
    expect(split.host).toEqual({ scanRoots: ['/work'] })
    expect(split.host).not.toHaveProperty('quitSessions')
  })

  it('sends whether to look for updates to the host, which keeps it, and lays the host\'s value over Floti\'s', () => {
    const split = splitSettingsPatch({ updateCheck: false, theme: 'dark' })

    expect(split.host).toEqual({ updateCheck: false })
    expect(split.own).toEqual({ theme: 'dark' })
    expect(settingsWithHost({ ...DEFAULT_SETTINGS, updateCheck: false }, hostSettings()).updateCheck).toBe(true)
  })

  it('sends every setting that governs a host\'s sessions to that host, and keeps none of them on this device', () => {
    const split = splitSettingsPatch({
      terminalShell: '/bin/zsh',
      transcriptArchiveMaxBytes: 2048,
      browserMcp: false,
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 2,
      agentSessionsPerHost: 3,
      agentDepth: 1,
      agentStartsPerParent: 5,
      agentCommandsPerParent: 6,
      defaultBackend: 'codex',
      browserMcpLocalOnly: true,
      theme: 'dark'
    })

    expect(split.host).toEqual({
      terminalShell: '/bin/zsh',
      transcriptArchiveMaxBytes: 2048,
      browserMcp: false,
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 2,
      agentSessionsPerHost: 3,
      agentDepth: 1,
      agentStartsPerParent: 5,
      agentCommandsPerParent: 6,
      defaultBackend: 'codex'
    })
    // What limits this device's own browser pane stays on this device.
    expect(split.own).toEqual({ browserMcpLocalOnly: true, theme: 'dark' })
    for (const key of HOST_SETTING_KEYS) expect(HOST_WORKSPACE_KEYS, key).toContain(key)
  })

  it('reads and writes the program a host runs for each agent, one changed keeping every other agent’s', () => {
    const host = hostSettings({ backendPaths: { 'claude-code': '/opt/claude', pi: '/opt/pi' } })
    const read = settingsWithHost(DEFAULT_SETTINGS, host).backendPaths
    expect(read).toEqual({ 'claude-code': '/opt/claude', pi: '/opt/pi' })
    expect(settingsWithHost(DEFAULT_SETTINGS, hostSettings()).backendPaths).toEqual({})

    const chosen = backendPathsWith(read, 'claude-code', '/usr/bin/claude')
    expect(splitSettingsPatch({ backendPaths: chosen }).host).toEqual({
      backendPaths: { 'claude-code': '/usr/bin/claude', pi: '/opt/pi' }
    })
    // Cleared, the host finds its own.
    expect(splitSettingsPatch({ backendPaths: backendPathsWith(read, 'claude-code', null) }).host).toEqual({
      backendPaths: { pi: '/opt/pi' }
    })
    expect(splitSettingsPatch({ backendPaths: chosen }).own).toEqual({})
  })

  it('lays a write’s program changes over the host’s map: a path sets that agent’s, null takes it out, every other agent keeps its own', () => {
    const held = { 'claude-code': '/opt/claude', pi: '/opt/pi', codex: '/opt/codex' }
    expect(settingsPatchOver({ backendPaths: { 'claude-code': null, pi: '/usr/bin/pi' }, agentDepth: 2 }, held)).toEqual({
      backendPaths: { pi: '/usr/bin/pi', codex: '/opt/codex' },
      agentDepth: 2
    })
    // A write that names no program leaves the map alone, sending none of it.
    expect(settingsPatchOver({ agentDepth: 2 }, held)).toEqual({ agentDepth: 2 })
  })

  it('lays every one of a host\'s settings over this device\'s, and leaves this device\'s own as they are', () => {
    const host = hostSettings({
      terminalShell: '/bin/fish',
      transcriptArchiveMaxBytes: 4096,
      browserMcp: false,
      browserMcpLocalOnly: true,
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 1,
      agentSessionsPerHost: 2,
      agentDepth: 3,
      agentStartsPerParent: 4,
      agentCommandsPerParent: 5,
      defaultBackend: 'codex'
    })
    const shown = settingsWithHost({ ...DEFAULT_SETTINGS, theme: 'dark', browserMcpLocalOnly: false }, host)

    expect(shown).toMatchObject({
      terminalShell: '/bin/fish',
      transcriptArchiveMaxBytes: 4096,
      browserMcp: false,
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 1,
      agentSessionsPerHost: 2,
      agentDepth: 3,
      agentStartsPerParent: 4,
      agentCommandsPerParent: 5,
      defaultBackend: 'codex',
      theme: 'dark',
      // The host's copy is never the device's pane's.
      browserMcpLocalOnly: false
    })
    expect(settingsWithHost(DEFAULT_SETTINGS, null)).toBe(DEFAULT_SETTINGS)
  })

  it('keeps the tabs, panes and splits on this device, never in the host', () => {
    const paneLayout = {
      root: {
        axis: 'row' as const,
        children: [
          { panes: [{ kind: 'session' as const, id: 7 }], activeId: 'session:7' },
          { panes: [{ kind: 'settings' as const }], activeId: 'settings' }
        ],
        sizes: [0.3, 0.7]
      },
      focused: 1
    }
    const split = splitSettingsPatch({ paneLayout })

    expect(split.own).toEqual({ paneLayout })
    expect(split.host).toEqual({})
  })

  it('keeps which children are shown, shrunk or opened as tabs, and the setting for it, on this device', () => {
    const paneLayout = {
      root: { panes: [{ kind: 'session' as const, id: 7 }], activeId: 'session:7' },
      focused: 0
    }
    const split = splitSettingsPatch({ paneLayout })

    expect(split.own).toEqual({ paneLayout })
    expect(split.host).toEqual({})
  })
})

it('carries the request a session waits on, for its chat to answer', () => {
  const waiting = { id: 9, activity: 'waiting', waitingFor: 'permission prompt', message: null, conversationId: null } as unknown as P.SessionActivityState
  const prompt = { id: 'p1', tool: 'Bash', action: 'run', text: 'ls', answers: ['deny'] } as P.SessionPrompt
  const [asking, plain] = activityFromHost([{ ...waiting, prompt }, waiting])
  expect(asking?.prompt).toEqual(prompt)
  expect(plain).not.toHaveProperty('prompt')
})

it('carries what a session on a local model waits for, and how far that is', () => {
  const reading = { id: 9, activity: 'busy', waitingFor: null, message: null, conversationId: null, doing: { kind: 'readingMessage' }, progress: 64 } as unknown as P.SessionActivityState
  const [state] = activityFromHost([reading])
  expect(state).toMatchObject({ doing: { kind: 'readingMessage' }, progress: 64 })
})
