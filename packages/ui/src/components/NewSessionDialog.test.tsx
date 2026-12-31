import type { InstalledBackend } from '@floti/core/types'
import { cleanup, render, screen, within, type RenderResult } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import {
  EMPTY_INVENTORY,
  type HistorySession,
  type LaunchAgent,
  type LaunchAgents,
  type LiveSession,
  type Profile,
  type Project
} from '@floti/core/types'
import type { LauncherProjectActions } from './LauncherProjects'
import { LocalModelsContext } from './LocalModelsContext'
import { NewSessionDialog, type NewSessionDialogProps } from './NewSessionDialog'
import { LOCAL_STATE } from './settings/localModels.testkit'

const HOME = 'C:\\Users\\someone'
const WORKSPACE = `${HOME}\\.harness\\dev`
const NOW = Date.UTC(2026, 9, 2, 12, 0, 0)
const HOUR = 3_600_000

function project(name: string, path = `${WORKSPACE}\\repos\\${name}`): Project {
  return {
    path,
    name,
    kind: 'repo',
    workspacePath: WORKSPACE,
    hasClaudeDir: true,
    inventory: EMPTY_INVENTORY,
    git: null
  }
}

const dev: Project = { ...project('dev', WORKSPACE), kind: 'workspace' }
const timepiece = project('timepiece')
const builder = project('TimePiece-Builder')
const floti = project('floti')
const PROJECTS = [dev, floti, builder, timepiece]

function profile(id: number, name: string, overlays: string[], patch: Partial<Profile> = {}): Profile {
  return {
    id,
    name,
    root: WORKSPACE,
    overlays,
    access: overlays,
    models: { 'claude-code': 'opus' },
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

const devProfile = profile(1, 'dev', [WORKSPACE], { permissionMode: 'auto' })
const timepieceProfile = profile(2, 'Timepiece', [WORKSPACE, timepiece.path], {
  permissionMode: 'bypassPermissions'
})
const PROFILES = [timepieceProfile, devProfile]

function conversation(sessionId: string, title: string, lastAt: number): HistorySession {
  return {
    sessionId,
    project: timepiece.path,
    projectName: 'timepiece',
    promptCount: 3,
    firstAt: lastAt - HOUR,
    lastAt,
    firstPrompt: title,
    title,
    titleFallback: false,
    label: null,
    transcriptFile: `${HOME}\\.claude\\projects\\x\\${sessionId}.jsonl`,
    transcriptBytes: 2048,
    projectExists: true,
    archive: null,
    archivedMessages: null
  }
}

const payroll = conversation('a1', 'payroll export fix', NOW - 20 * HOUR)
const breaks = conversation('a2', 'named breaks rollout', NOW - 4 * 24 * HOUR)

function renderDialog(overrides: Partial<NewSessionDialogProps> = {}): NewSessionDialogProps {
  const props: NewSessionDialogProps = {
    projects: PROJECTS,
    recency: new Map([
      [floti.path.toLowerCase(), NOW - HOUR],
      [timepiece.path.toLowerCase(), NOW - 2 * HOUR]
    ]),
    live: [],
    profiles: PROFILES,
    home: HOME,
    initialPath: null,
    resumable: new Map([[timepiece.path.toLowerCase(), [payroll, breaks]]]),
    onShowing: vi.fn(),
    busy: false,
    error: null,
    now: NOW,
    onStart: vi.fn(),
    onDismiss: vi.fn(),
    ...overrides
  }
  lastView = render(<NewSessionDialog {...props} />, {
    wrapper: ({ children }) => <LocalModelsContext.Provider value={{ state: LOCAL_STATE, onOpen: () => undefined, onSetUp: null }}>{children}</LocalModelsContext.Provider>
  })
  return props
}

const projectActions = (overrides: Partial<LauncherProjectActions> = {}): LauncherProjectActions => ({
  pinned: [],
  onTogglePin: vi.fn(),
  onOpen: vi.fn(),
  onFiles: vi.fn(),
  onLaunch: vi.fn(),
  ...overrides
})

/** The last dialog rendered, for a test that hands it new props. */
let lastView: Pick<RenderResult, 'rerender'> | null = null

const dialog = (): HTMLElement => screen.getByRole('dialog', { name: 'New session' })
/** The folder list - the pickers' own options are options too. */
const list = (): HTMLElement => within(dialog()).getByRole('listbox', { name: 'Folders' })
const options = (): string[] =>
  within(list())
    .getAllByRole('option')
    .map((option) => option.getAttribute('aria-label') ?? '')
const highlighted = (): string | null =>
  within(list())
    .getAllByRole('option')
    .find((option) => option.getAttribute('aria-selected') === 'true')
    ?.getAttribute('aria-label') ?? null
const sentence = (): string => dialog().querySelector('[data-launch-sentence]')?.textContent ?? ''
const picker = (name: string): HTMLSelectElement =>
  within(dialog()).getByRole('combobox', { name }) as HTMLSelectElement

describe('NewSessionDialog', () => {
  it('opens on the field, with the folder it was opened on first and the rest by when they were last used', () => {
    const props = renderDialog({ initialPath: dev.path })
    expect(document.activeElement).toBe(within(dialog()).getByRole('combobox', { name: 'Folder' }))
    expect(options().slice(0, 4)).toEqual(['dev', 'floti', 'timepiece', 'TimePiece-Builder'])
    expect(highlighted()).toBe('dev')
    expect(props.onShowing).toHaveBeenLastCalledWith([dev.path, floti.path, timepiece.path, builder.path])
  })

  it('narrows to what is typed, marks the match, and starts the first folder with the profile most about it', async () => {
    const props = renderDialog()
    await userEvent.keyboard('time')
    expect(options()).toEqual([
      'timepiece',
      'Resume payroll export fix',
      'Resume named breaks rollout',
      'TimePiece-Builder'
    ])
    const first = within(list()).getByRole('option', { name: 'timepiece' })
    expect(first.querySelector('.text-accent-text')?.textContent).toBe('time')

    expect(picker('Profile').selectedOptions[0]?.textContent).toBe('Timepiece')
    expect(picker('Permissions').value).toBe('bypassPermissions')
    expect(sentence()).toBe(
      'Runs claude in ~\\.harness\\dev\\repos\\timepiece with the Timepiece profile, composing dev and timepiece, and --model opus --permission-mode bypassPermissions.'
    )

    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenCalledWith({
      project: timepiece,
      profileId: timepieceProfile.id,
      permissionMode: 'bypassPermissions',
      resume: null,
      beside: false,
      agent: null,
      // Before the host's backends are read, the launch goes to the default agent CLI.
      backend: 'claude-code',
      // What the Model and Effort pickers show is what is sent: the profile's.
      chosen: { model: 'opus', effort: null }
    })
  })

  it('walks into a folder’s conversations with the arrows and reopens one', async () => {
    const props = renderDialog({ agents: AGENTS })
    await userEvent.keyboard('timepiece{ArrowDown}{ArrowDown}')
    expect(highlighted()).toBe('Resume named breaks rollout')
    expect(within(list()).getByRole('option', { name: 'Resume named breaks rollout' }).textContent).toContain(
      '4d'
    )
    expect(sentence()).toMatch(/^Resumes “named breaks rollout” with claude --resume in ~\\\.harness/)

    await userEvent.keyboard('{ArrowDown}{ArrowDown}{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}{ArrowUp}')
    expect(highlighted()).toBe('timepiece')
    await userEvent.keyboard('{ArrowDown}{Enter}')
    expect(props.onStart).toHaveBeenCalledWith(
      expect.objectContaining({ project: timepiece, resume: payroll, profileId: timepieceProfile.id })
    )
  })

  it('shows conversations only under the highlighted folder, which moves them as it moves', async () => {
    renderDialog({ initialPath: floti.path })
    expect(options()).not.toContain('Resume payroll export fix')
    await userEvent.keyboard('{ArrowDown}')
    expect(highlighted()).toBe('timepiece')
    expect(options().slice(0, 4)).toEqual([
      'floti',
      'timepiece',
      'Resume payroll export fix',
      'Resume named breaks rollout'
    ])
  })

  it('keeps a profile that was picked for whatever folder is highlighted next, and the mode follows it until changed', async () => {
    // Claude Code's descriptor has Auto, which the dev profile's mode is.
    const props = renderDialog({
      initialPath: floti.path,
      agents: { agents: [], bad: [], backends: [CLAUDE_BACKEND], folder: '', readOnly: null, shipped: [] }
    })
    expect(picker('Profile').value).toBe('')
    expect(picker('Permissions').value).toBe('')
    expect(sentence()).toBe('Runs claude in ~\\.harness\\dev\\repos\\floti.')

    await userEvent.selectOptions(picker('Profile'), 'dev')
    expect(picker('Permissions').value).toBe('auto')
    await userEvent.click(within(list()).getByRole('option', { name: 'timepiece' }))
    expect(picker('Profile').selectedOptions[0]?.textContent).toBe('dev')

    await userEvent.selectOptions(picker('Permissions'), 'Plan')
    await userEvent.selectOptions(picker('Profile'), 'Timepiece')
    expect(picker('Permissions').value).toBe('plan')

    // Enter from a picker starts it too, with what the pickers say.
    picker('Profile').focus()
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ project: timepiece, profileId: timepieceProfile.id, permissionMode: 'plan' })
    )

    await userEvent.selectOptions(picker('Profile'), 'No profile')
    await userEvent.selectOptions(picker('Permissions'), 'Default')
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ profileId: null, permissionMode: null, beside: false })
    )
  })

  it('starts beside with Ctrl+Enter or its button, and only highlights on a click', async () => {
    const props = renderDialog()
    await userEvent.click(within(list()).getByRole('option', { name: 'TimePiece-Builder' }))
    expect(props.onStart).not.toHaveBeenCalled()
    expect(highlighted()).toBe('TimePiece-Builder')
    // The click left the field focused, so the keyboard carries on from there.
    await userEvent.keyboard('{Control>}{Enter}{/Control}')
    expect(props.onStart).toHaveBeenLastCalledWith(expect.objectContaining({ project: builder, beside: true }))

    await userEvent.click(within(dialog()).getByRole('button', { name: /Open beside/ }))
    expect(props.onStart).toHaveBeenCalledTimes(2)

    await userEvent.dblClick(within(list()).getByRole('option', { name: 'dev' }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ project: dev, profileId: devProfile.id, beside: false })
    )
  })

  it('opens a terminal in the highlighted folder with Alt+Enter or its button, beside with Ctrl', async () => {
    const onTerminal = vi.fn()
    const props = renderDialog({ onTerminal })
    await userEvent.click(within(list()).getByRole('option', { name: 'TimePiece-Builder' }))
    await userEvent.keyboard('{Alt>}{Enter}{/Alt}')
    expect(onTerminal).toHaveBeenLastCalledWith(builder, false)
    await userEvent.keyboard('{Control>}{Alt>}{Enter}{/Alt}{/Control}')
    expect(onTerminal).toHaveBeenLastCalledWith(builder, true)
    await userEvent.click(within(dialog()).getByRole('button', { name: /Terminal$/ }))
    expect(onTerminal).toHaveBeenCalledTimes(3)
    expect(props.onStart).not.toHaveBeenCalled()
  })

  it('offers no terminal when nothing handles one', () => {
    renderDialog()
    expect(within(dialog()).queryByRole('button', { name: /Terminal$/ })).toBeNull()
  })

  it('says what is already running in the folder, and why a launch failed', () => {
    const live = [
      { pid: 41, cwd: timepiece.path.toUpperCase(), name: 'accruals report', hostSessionId: 3 },
      { pid: 42, cwd: timepiece.path, name: null, hostSessionId: null }
    ] as LiveSession[]
    renderDialog({ initialPath: timepiece.path, live, error: 'Claude Code CLI not found.' })

    expect(within(list()).getByRole('option', { name: 'timepiece' }).textContent).toContain('2 running')
    expect(within(dialog()).getByRole('note').textContent).toBe(
      'Already running here: accruals report, pid 42. Another one could edit the same files.'
    )
    expect(within(dialog()).getByRole('alert').textContent).toBe('Claude Code CLI not found.')
  })

  it('starts nothing while a launch is in flight', async () => {
    const props = renderDialog({ busy: true })
    expect(within(dialog()).getByRole('button', { name: /Starting/ })).toHaveProperty('disabled', true)
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).not.toHaveBeenCalled()
  })

  it('lists the pinned projects first, by name, and what matches in one list once something is typed', async () => {
    renderDialog({ projectActions: projectActions({ pinned: [timepiece.path, builder.path, `${WORKSPACE}\\repos\\gone`] }), initialPath: dev.path })
    expect(options()).toEqual(['timepiece', 'TimePiece-Builder', 'dev', 'floti'])
    expect(within(list()).getByText('folder gone')).toBeTruthy()
    await userEvent.keyboard('dev')
    expect(within(list()).queryByText('Pinned')).toBeNull()
    expect(options()[0]).toBe('dev')
  })

  it('starts in a project with one press on its row’s button, on the program picked from its menu, and opens its page and files', async () => {
    const actions = projectActions()
    renderDialog({ projectActions: actions, agents: { ...AGENTS, backends: [CLAUDE_BACKEND, { id: 'codex', name: 'Codex', models: [], efforts: [], auto: false }] } })
    const button = within(list()).getByRole('button', { name: 'Start a session in dev' })
    await userEvent.click(button)
    expect(actions.onLaunch).toHaveBeenCalledWith(dev)
    await userEvent.pointer({ keys: '[MouseRight]', target: button })
    await userEvent.click(screen.getByRole('menuitem', { name: 'Start Codex' }))
    expect(actions.onLaunch).toHaveBeenLastCalledWith(dev, 'codex')
    await userEvent.click(within(list()).getByRole('button', { name: 'Open dev' }))
    expect(actions.onOpen).toHaveBeenCalledWith(dev)
    await userEvent.click(within(list()).getByRole('button', { name: 'Files of dev' }))
    expect(actions.onFiles).toHaveBeenCalledWith(dev)
    await userEvent.click(within(list()).getByRole('button', { name: 'Pin dev' }))
    expect(actions.onTogglePin).toHaveBeenCalledWith(dev.path)
  })

  it('says it is scanning, or why the folders could not be read, before it says there are none', () => {
    const folders = { scanning: true, onRescan: vi.fn(), onNewWorkspace: vi.fn() }
    const props = renderDialog({ projects: [], folders })
    expect(within(dialog()).getByText('Scanning…')).toBeTruthy()
    lastView!.rerender(<NewSessionDialog {...props} folders={{ ...folders, scanning: false, error: 'EACCES' }} />)
    expect(within(dialog()).getByText('The folders could not be read. EACCES')).toBeTruthy()
    lastView!.rerender(<NewSessionDialog {...props} folders={{ ...folders, scanning: false }} />)
    expect(within(dialog()).getByText('No folders yet.')).toBeTruthy()
  })

  it('lists every folder, and says when nothing matches', async () => {
    const many = Array.from({ length: 9 }, (_, i) => project(`repo-${String(i)}`))
    renderDialog({ projects: many })
    expect(options()).toHaveLength(9)
    await userEvent.keyboard('zzz')
    expect(within(dialog()).getByText('No folders match “zzz”.')).toBeTruthy()
    expect(sentence()).toBe('')
  })

  it('closes on Escape and gives focus back to where it was', async () => {
    const before = document.createElement('button')
    document.body.append(before)
    before.focus()
    const props = renderDialog()
    expect(document.activeElement).not.toBe(before)
    await userEvent.keyboard('{Escape}')
    expect(props.onDismiss).toHaveBeenCalledTimes(1)
    expect(document.activeElement).toBe(before)
    before.remove()
  })
})

describe('NewSessionDialog with more than one host connected', () => {
  const HOSTS = [
    { id: 'local', name: 'This PC', remote: false },
    { id: 'h1', name: 'build-box', remote: true }
  ]

  it('names the host it starts on, lists only what it is given for that host, and switches to another', async () => {
    const onHostChange = vi.fn()
    renderDialog({ hosts: HOSTS, host: 'local', onHostChange })

    const switcher = within(dialog()).getByRole('radiogroup', { name: 'Host' })
    expect(within(switcher).getByRole('radio', { name: 'This PC' }).getAttribute('aria-checked')).toBe('true')
    expect(within(switcher).getByRole('radio', { name: 'build-box' }).getAttribute('aria-checked')).toBe('false')

    await userEvent.click(within(switcher).getByRole('radio', { name: 'build-box' }))
    expect(onHostChange).toHaveBeenCalledWith('h1')
  })

  it('names no host and offers no switch with only this PC', () => {
    renderDialog({ hosts: [HOSTS[0]!], host: 'local' })
    expect(within(dialog()).queryByRole('radiogroup', { name: 'Host' })).toBeNull()
  })
})

// ---------------------------------------------------------------------------
// The Agent picker (A17-A20, A25)
// ---------------------------------------------------------------------------

function launchAgent(name: string, patch: Partial<LaunchAgent> = {}): LaunchAgent {
  return {
    name,
    description: `${name} does its work.`,
    file: `${name}.md`,
    hash: null,
    backends: ['claude-code'],
    listedBackends: ['claude-code'],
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

const researchLead = launchAgent('research-lead', {
  description: 'Researches a new project with you and writes the plan.',
  models: { 'claude-code': 'opus' },
  efforts: { 'claude-code': 'xhigh' },
  permission: 'plan',
  profile: 'dev',
  allowedTools: ['Read', 'Grep'],
  disallowedTools: ['Edit', 'Write'],
  canStart: true
})
const workerAgent = launchAgent('worker', {
  description: 'Does one piece of work in its own worktree.',
  permission: 'acceptEdits',
  worktree: true,
  disallowedTools: ['mcp__floti-plugin-trackr__create']
})
const docsWriter = launchAgent('docs-writer', { backends: [], listedBackends: ['codex'] })
const CLAUDE_BACKEND: InstalledBackend = { id: 'claude-code', name: 'Claude Code', models: ['opus', 'sonnet', 'haiku', 'fable'], efforts: ['low', 'medium', 'high', 'xhigh', 'max'], auto: true, resumeCommand: 'claude --resume' }
const AGENTS: LaunchAgents = {
  agents: [docsWriter, researchLead, workerAgent],
  bad: [{ name: 'deploy-check', file: 'deploy-check.md', problem: 'permission must be plan or auto', problems: [], hash: null }],
  backends: [CLAUDE_BACKEND],
  folder: '',
  readOnly: null,
  shipped: []
}
const inGit = (of: Project): Project => ({
  ...of,
  git: { branch: 'main', detached: false, dirty: 0, ahead: 0, behind: 0 }
})

/** What the Model picker lists; it is closed again after. */
const models = async (): Promise<string[]> => {
  await userEvent.click(picker('Model'))
  const rows = within(screen.getByRole('listbox', { name: 'Models' })).getAllByRole('option')
  const names = rows.map((row) => row.textContent ?? '')
  await userEvent.keyboard('{Escape}')
  return names
}
const chooseModel = async (name: string): Promise<void> => {
  await userEvent.click(picker('Model'))
  await userEvent.click(within(screen.getByRole('listbox', { name: 'Models' })).getByRole('option', { name }))
}

/** The Agent picker's rows: name, second line, and whether it is disabled. */
const agentRows = (): { name: string; detail: string; disabled: boolean }[] =>
  Array.from(picker('Role').options).map((option) => ({
    name: option.label,
    detail: option.dataset.detail ?? '',
    disabled: option.disabled
  }))

describe('NewSessionDialog: the Agent picker', () => {
  it('comes first at No role, lists each role with its description, one that cannot run here and a bad file disabled with why', () => {
    renderDialog({ agents: AGENTS })
    const footer = picker('Role').closest('div')!
    expect(within(footer).getAllByRole('combobox')[0]).toBe(picker('Role'))
    expect(picker('Role').value).toBe('')
    expect(agentRows()).toEqual([
      { name: 'No role', detail: 'A session with no role.', disabled: false },
      { name: 'docs-writer', detail: 'Runs only on codex, which This PC does not have.', disabled: true },
      { name: 'research-lead', detail: 'Researches a new project with you and writes the plan.', disabled: false },
      { name: 'worker', detail: 'Does one piece of work in its own worktree.', disabled: false },
      { name: 'deploy-check', detail: 'Cannot be loaded: permission must be plan or auto', disabled: true }
    ])
    // The bad file is set apart under a rule.
    expect(picker('Role').querySelector('hr')?.nextElementSibling?.getAttribute('data-agent-option')).toBe(
      'deploy-check'
    )
    expect(dialog().querySelector('footer')?.textContent).toContain('Tab Role')
    expect(dialog().querySelector('[data-agent-note]')).toBeNull()
  })

  it('fills the pickers with the agent’s values, says whose they are, and starts with them and the agent', async () => {
    const props = renderDialog({ agents: AGENTS, initialPath: timepiece.path })
    await userEvent.selectOptions(picker('Role'), 'research-lead')
    expect(picker('Profile').selectedOptions[0]?.textContent).toBe('dev')
    expect(picker('Model').value).toBe('opus')
    expect(picker('Effort').value).toBe('xhigh')
    expect(picker('Permissions').value).toBe('plan')
    expect(dialog().querySelector('[data-agent-note]')?.textContent).toBe(
      "Model, effort, permissions and profile come from research-lead."
    )
    expect(sentence()).toBe(
      "Runs claude in ~\\.harness\\dev\\repos\\timepiece as the research-lead role with the dev profile, composing dev, and --model opus --effort xhigh --permission-mode plan and its tool rules. Its instructions go in after the project’s. It can start agents of its own."
    )
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenCalledWith({
      project: timepiece,
      profileId: devProfile.id,
      permissionMode: 'plan',
      resume: null,
      beside: false,
      agent: 'research-lead',
      backend: 'claude-code',
      chosen: { model: 'opus', effort: 'xhigh' }
    })
  })

  it('keeps a picker the person changed, and another agent changes only the untouched ones', async () => {
    const props = renderDialog({ agents: AGENTS, initialPath: timepiece.path })
    await userEvent.selectOptions(picker('Effort'), 'low')
    await userEvent.selectOptions(picker('Role'), 'research-lead')
    expect(picker('Effort').value).toBe('low')
    expect(picker('Permissions').value).toBe('plan')
    expect(dialog().querySelector('[data-agent-note]')?.textContent).toBe(
      "Model, permissions and profile come from research-lead."
    )
    await userEvent.selectOptions(picker('Permissions'), 'Default')
    await userEvent.selectOptions(picker('Role'), '')
    // Back to the folder's profile and its values, but for what was changed.
    expect(picker('Profile').selectedOptions[0]?.textContent).toBe('Timepiece')
    expect(picker('Model').value).toBe('opus')
    expect(picker('Effort').value).toBe('low')
    expect(picker('Permissions').value).toBe('')
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ agent: null, permissionMode: null, chosen: { model: 'opus', effort: 'low' } })
    )
  })

  it('offers Model and Effort for every start, and Backend only while two or more backends are installed, narrowed to the agent’s', async () => {
    renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND] }, initialPath: timepiece.path })
    expect(picker('Model').value).toBe('opus')
    expect(picker('Effort').value).toBe('')
    expect(within(dialog()).queryByRole('combobox', { name: 'Program' })).toBeNull()
  })

  it('draws the Backend picker with two backends installed, and an agent narrows it to its own', async () => {
    const OTHER: InstalledBackend = { id: 'other-agent', name: 'Other Agent', models: ['small', 'large'], efforts: ['low', 'medium', 'high'], auto: false }
    renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, OTHER] } })
    expect(Array.from(picker('Program').options).map((option) => option.textContent)).toEqual([
      'Claude Code',
      'Other Agent'
    ])
    expect(picker('Program').value).toBe('claude-code')
    await userEvent.selectOptions(picker('Role'), 'research-lead')
    // One backend left: there is nothing to choose, so no picker.
    expect(within(dialog()).queryByRole('combobox', { name: 'Program' })).toBeNull()
  })

  it('starts on the default agent CLI, naming it and not Claude Code, and on the first installed when the host lacks it', async () => {
    const CODEX: InstalledBackend = { id: 'codex', name: 'Codex', models: ['gpt-6'], efforts: ['low', 'high'], auto: false }
    const props = renderDialog({
      agents: { ...AGENTS, backends: [CLAUDE_BACKEND, CODEX] },
      initialPath: floti.path,
      defaultBackend: 'codex'
    })
    expect(picker('Program').value).toBe('codex')
    expect(sentence()).toBe('Runs Codex in ~\\.harness\\dev\\repos\\floti.')
    // Beside its value, the chosen CLI's brand mark.
    expect(picker('Program').parentElement?.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark')).toBe('codex')
    expect(sentence().toLowerCase()).not.toContain('claude')
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'codex', agent: null }))
    cleanup()

    renderDialog({ agents: { ...AGENTS, backends: [CODEX, CLAUDE_BACKEND] }, defaultBackend: 'retired-agent' })
    expect(picker('Program').value).toBe('codex')
  })

  it('reopens a conversation on the backend that ran it, whatever the default', async () => {
    const CODEX: InstalledBackend = { id: 'codex', name: 'Codex', models: [], efforts: [], auto: false }
    const props = renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, CODEX] }, defaultBackend: 'codex' })
    await userEvent.keyboard('timepiece{ArrowDown}{Enter}')
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ resume: payroll, backend: 'claude-code' }))
  })

  it('names a local model in its sentence by its name, and starts it by its id', async () => {
    const props = renderDialog({ agents: { ...AGENTS, backends: [{ ...CLAUDE_BACKEND, localModels: true }] }, initialPath: floti.path })
    await userEvent.click(picker('Model'))
    await userEvent.click(screen.getByRole('option', { name: /Finch Code 8B/ }))
    expect(sentence()).toContain('--model Finch Code 8B')
    await userEvent.click(screen.getByRole('button', { name: /Start/ }))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ chosen: { model: 'local/finch', effort: null } }))
  })

  it('names the default agent CLI before the host’s backends are read, and sends it', async () => {
    const props = renderDialog({ agents: null, initialPath: floti.path, defaultBackend: 'codex' })
    // Unread, Codex has no descriptor: Floti's own name for it stands in.
    expect(sentence()).toBe('Runs Codex in ~\\.harness\\dev\\repos\\floti.')
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'codex' }))
  })

  it('locks a picked conversation to the backend that recorded it, sending none of another backend’s choices', async () => {
    const CODEX: InstalledBackend = {
      id: 'codex',
      name: 'Codex',
      models: ['gpt-6.3', 'gpt-6.3-mini'],
      efforts: ['low', 'medium', 'high', 'ultra'],
      auto: true,
      resumeCommand: 'codex resume'
    }
    const onCodex: HistorySession = { ...conversation('c1', 'codex refactor', NOW - HOUR), backend: 'codex' }
    const props = renderDialog({
      agents: { ...AGENTS, backends: [CLAUDE_BACKEND, CODEX] },
      initialPath: timepiece.path,
      resumable: new Map([[timepiece.path.toLowerCase(), [onCodex, payroll]]])
    })
    // A new session on Claude Code takes the Timepiece profile's opus.
    expect(picker('Model').value).toBe('opus')
    await userEvent.keyboard('{ArrowDown}')
    // Reopening the Codex conversation: Codex's pickers, its default model, no Backend choice.
    expect(within(dialog()).queryByLabelText('Program')).toBeNull()
    expect(picker('Model').value).toBe('')
    expect(await models()).toEqual(['Default', 'gpt-6.3', 'gpt-6.3-mini', 'Other…'])
    expect(sentence()).toMatch(/^Resumes “codex refactor” with codex resume in /)
    expect(sentence()).not.toContain('opus')
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ resume: onCodex, backend: 'codex', chosen: { model: null, effort: null } })
    )
  })

  it('offers the chosen backend’s models, efforts and modes, Auto only where it has it, and sends what it shows', async () => {
    const OTHER: InstalledBackend = {
      id: 'other-agent',
      name: 'Other Agent',
      models: ['small', 'large'],
      efforts: ['low', 'medium', 'high'],
      auto: false
    }
    const props = renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, OTHER] }, initialPath: timepiece.path })
    const labels = (name: string): string[] => Array.from(picker(name).options).map((option) => option.textContent ?? '')
    expect(await models()).toEqual(['Default', 'opus', 'sonnet', 'haiku', 'fable', 'Other…'])
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium', 'high', 'xhigh', 'max'])
    expect(labels('Permissions')).toEqual(['Default', 'Plan', 'Ask first', 'Accept edits', 'Don’t ask', 'Bypass permissions', 'Auto'])

    await userEvent.selectOptions(picker('Program'), 'Other Agent')
    // The folder's profile keeps opus for Claude Code alone: Other Agent
    // starts on its own default.
    expect(picker('Model').value).toBe('')
    expect(await models()).toEqual(['Default', 'small', 'large', 'Other…'])
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium', 'high'])
    expect(labels('Permissions')).toEqual(['Default', 'Plan', 'Ask first', 'Accept edits', 'Don’t ask', 'Bypass permissions'])
    await chooseModel('large')
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ backend: 'other-agent', chosen: { model: 'large', effort: null } })
    )
  })

  it('offers Codex’s own levels for the chosen model, past max included, and shows Default for a model that lacks the one picked', async () => {
    const CODEX: InstalledBackend = {
      id: 'codex',
      name: 'Codex',
      models: ['gpt-6.2-astra', 'gpt-6.3-astra', 'gpt-6.3-mini'],
      efforts: ['low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'],
      modelEfforts: {
        'gpt-6.2-astra': ['low', 'medium', 'high', 'xhigh', 'max', 'ultra'],
        'gpt-6.3-mini': ['low', 'medium']
      },
      auto: true
    }
    const props = renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, CODEX] }, initialPath: timepiece.path })
    const labels = (name: string): string[] => Array.from(picker(name).options).map((option) => option.textContent ?? '')
    // Claude Code keeps its five.
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium', 'high', 'xhigh', 'max'])

    await userEvent.selectOptions(picker('Program'), 'Codex')
    await chooseModel('gpt-6.2-astra')
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'])
    await chooseModel('gpt-6.3-astra')
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'])
    await userEvent.selectOptions(picker('Effort'), 'ultra')
    expect(picker('Effort').value).toBe('ultra')

    await chooseModel('gpt-6.3-mini')
    expect(labels('Effort')).toEqual(['Default', 'low', 'medium'])
    expect(picker('Effort').value).toBe('')

    await chooseModel('gpt-6.3-astra')
    await userEvent.selectOptions(picker('Effort'), 'ultra')
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ backend: 'codex', chosen: { model: 'gpt-6.3-astra', effort: 'ultra' } })
    )
  })

  it('starts an Antigravity model with one of its own levels', async () => {
    const ANTIGRAVITY: InstalledBackend = {
      id: 'antigravity',
      name: 'Antigravity',
      models: ['gemini-4-neon', 'gemini-4-carbon', 'gemini-pro-orchestrator'],
      efforts: ['low', 'medium', 'high', 'xhigh'],
      modelEfforts: {
        'gemini-4-neon': ['low', 'medium', 'high', 'xhigh'],
        'gemini-4-carbon': ['low', 'medium', 'high'],
        'gemini-pro-orchestrator': []
      },
      auto: false
    }
    const props = renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, ANTIGRAVITY] }, initialPath: timepiece.path })
    await userEvent.selectOptions(picker('Program'), 'Antigravity')
    expect(await models()).toEqual(['Default', 'gemini-4-neon', 'gemini-4-carbon', 'gemini-pro-orchestrator', 'Other…'])
    await chooseModel('gemini-4-carbon')
    expect(Array.from(picker('Effort').options).map((option) => option.value)).toEqual(['', 'low', 'medium', 'high'])
    await userEvent.selectOptions(picker('Effort'), 'high')
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({ backend: 'antigravity', chosen: { model: 'gemini-4-carbon', effort: 'high' } })
    )
  })

  it('sends a typed model whole, and Enter on the Model picker starts rather than opening it', async () => {
    const props = renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND] }, initialPath: timepiece.path })
    await userEvent.click(picker('Model'))
    await userEvent.keyboard('ollama/qwen2.5-coder:7b{Enter}')
    expect(props.onStart).not.toHaveBeenCalled()
    expect(sentence()).toContain('--model ollama/qwen2.5-coder:7b')
    expect(document.activeElement).toBe(picker('Model'))
    await userEvent.keyboard('{Enter}')
    expect(screen.queryByRole('listbox', { name: 'Models' })).toBeNull()
    expect(props.onStart).toHaveBeenCalledWith(
      expect.objectContaining({ chosen: { model: 'ollama/qwen2.5-coder:7b', effort: null } })
    )
  })

  it('says nothing about what of a profile’s projects a backend does not take, and keeps the sandbox line', async () => {
    const SANDBOXED: InstalledBackend = {
      id: 'other-agent',
      name: 'Other Agent',
      models: [],
      efforts: [],
      auto: false,
      sandboxRunsWorkspaceActions: true
    }
    renderDialog({ agents: { ...AGENTS, backends: [CLAUDE_BACKEND, SANDBOXED] }, initialPath: timepiece.path })
    await userEvent.selectOptions(picker('Program'), 'Other Agent')
    await userEvent.selectOptions(picker('Permissions'), 'Ask first')
    expect(dialog().textContent).not.toMatch(/will not take|starts without/)
    expect(dialog().querySelector('[data-sandbox-note]')?.textContent).toBe(
      'In Ask first, Other Agent runs commands and edits inside the workspace without asking; it asks before anything leaves it.'
    )
  })

  it('starts an agent with a command line as a plain terminal, saying it gets none of a session’s parts', async () => {
    const watcher = launchAgent('watcher', { command: 'npm run watch', backends: ['shell'], listedBackends: [] })
    const props = renderDialog({ agents: { ...AGENTS, agents: [watcher] }, initialPath: timepiece.path })
    await userEvent.selectOptions(picker('Role'), 'watcher')
    expect(dialog().querySelector('[data-plain-command]')?.textContent).toBe(
      'Runs as a plain terminal, with no tools, rules or history.'
    )
    for (const name of ['Profile', 'Model', 'Effort', 'Permissions']) {
      expect(within(dialog()).queryByRole('combobox', { name })).toBeNull()
    }
    expect(sentence()).toBe(
      'Runs npm run watch in ~\\.harness\\dev\\repos\\timepiece as a plain terminal, as the watcher role.'
    )
    await userEvent.click(within(dialog()).getByRole('button', { name: /Start$/ }))
    expect(props.onStart).toHaveBeenLastCalledWith(
      expect.objectContaining({
        agent: 'watcher',
        backend: 'shell',
        profileId: null,
        permissionMode: null,
        chosen: { model: null, effort: null }
      })
    )
  })

  it('names the new worktree of an agent that works in one, and outside git refuses with Start off', async () => {
    const repoFolder = inGit(timepiece)
    const props = renderDialog({ agents: AGENTS, projects: [repoFolder, floti], initialPath: repoFolder.path })
    await userEvent.selectOptions(picker('Role'), 'worker')
    expect(sentence()).toBe(
      "Runs claude in a new worktree, ~\\.harness\\dev\\repos\\timepiece\\.floti\\worktrees\\timepiece on branch agent/timepiece cut from main, as the worker role with the Timepiece profile, composing dev and timepiece, and --model opus --permission-mode acceptEdits and its tool rules. Its instructions go in after the project’s."
    )

    await userEvent.click(within(list()).getByRole('option', { name: 'floti' }))
    expect(dialog().querySelector('[data-launch-sentence]')).toBeNull()
    expect(dialog().querySelector('[data-launch-refused]')?.textContent).toBe(
      'worker needs a Git repository, and ~\\.harness\\dev\\repos\\floti is not in one. Pick another folder, or No role.'
    )
    expect(within(dialog()).getByRole('button', { name: /Start$/ })).toHaveProperty('disabled', true)
    expect(within(dialog()).getByRole('button', { name: /Open beside/ })).toHaveProperty('disabled', true)
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).not.toHaveBeenCalled()
  })

  it('switched to a host without the agent goes back to No role and says so', async () => {
    const hosts = [
      { id: 'local', name: 'This PC', remote: false },
      { id: 'buildbox', name: 'buildbox', remote: true }
    ]
    const props = renderDialog({ agents: AGENTS, hosts, host: 'local' })
    await userEvent.selectOptions(picker('Role'), 'research-lead')
    expect(picker('Model').value).toBe('opus')
    // buildbox's agents arrive once it is switched to.
    lastView!.rerender(
      <NewSessionDialog {...props} host="buildbox" agents={{ ...AGENTS, agents: [workerAgent] }} />
    )
    expect(picker('Role').value).toBe('')
    expect(dialog().querySelector('[data-agent-dropped]')?.textContent).toBe(
      'buildbox has no role called research-lead.'
    )
    // What the agent had set goes back to what it was before it.
    expect(picker('Effort').value).toBe('')
    // A host that has it keeps it.
    await userEvent.selectOptions(picker('Role'), 'worker')
    lastView!.rerender(<NewSessionDialog {...props} host="local" agents={AGENTS} />)
    expect(picker('Role').value).toBe('worker')
  })
})
