import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  EMPTY_INVENTORY,
  type HistorySession,
  type InstalledBackend,
  type LaunchAgent,
  type LaunchAgents,
  type Profile,
  type Project
} from '@floti/core/types'
import { NewTabMenu, type NewTabMenuProps } from './NewTabMenu'

const HOME = 'C:\\Users\\someone'
const WORKSPACE = `${HOME}\\.harness\\dev`
const NOW = Date.UTC(2026, 9, 3, 12, 0, 0)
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
const floti = project('floti')
const timepiece = project('timepiece')
const notes = project('notes')
const PROJECTS = [dev, floti, timepiece, notes]

function profile(id: number, name: string, overlays: string[], patch: Partial<Profile> = {}): Profile {
  return {
    id,
    name,
    root: WORKSPACE,
    overlays,
    access: overlays,
    model: null,
    effort: null,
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
const timepieceProfile = profile(2, 'Timepiece', [WORKSPACE, timepiece.path], { pinnedOrder: 0 })
const PROFILES = [devProfile, timepieceProfile]

function conversation(sessionId: string, title: string, lastAt: number): HistorySession {
  return {
    sessionId,
    project: floti.path,
    projectName: 'floti',
    promptCount: 3,
    firstAt: lastAt - HOUR,
    lastAt,
    firstPrompt: title,
    title,
    titleFallback: false,
    label: null,
    transcriptFile: null,
    transcriptBytes: null,
    projectExists: true,
    archive: null,
    archivedMessages: null
  }
}

let anchor: HTMLButtonElement

afterEach(() => anchor.remove())

function renderMenu(overrides: Partial<NewTabMenuProps> = {}) {
  anchor = document.createElement('button')
  anchor.textContent = '+'
  document.body.append(anchor)
  anchor.focus()
  const props: NewTabMenuProps = {
    anchor,
    projects: PROJECTS,
    recency: new Map([
      [timepiece.path.toLowerCase(), NOW - 5 * 60_000],
      [floti.path.toLowerCase(), NOW - 2 * HOUR],
      [dev.path.toLowerCase(), NOW - 26 * HOUR],
      [notes.path.toLowerCase(), NOW - 50 * HOUR]
    ]),
    live: [],
    profiles: PROFILES,
    home: HOME,
    initialPath: floti.path,
    resumable: new Map(),
    onShowing: vi.fn(),
    busy: false,
    error: null,
    now: NOW,
    onStart: vi.fn(),
    onProfile: vi.fn(),
    onBrowser: vi.fn(),
    onTerminal: vi.fn(),
    onDismiss: vi.fn(),
    ...overrides
  }
  const view = render(<NewTabMenu {...props} />)
  return { props, ...view }
}

/** Picks a session row, "Session" while the host's backends are not read, else the agent CLI's name. */
async function chooseSession(row = 'Session'): Promise<HTMLElement> {
  await userEvent.click(within(screen.getByRole('menu', { name: 'New tab' })).getByText(row))
  return screen.getByRole('dialog', { name: 'New session' })
}

describe('NewTabMenu: the kinds', () => {
  it('asks what kind of tab first', () => {
    renderMenu()
    const menu = screen.getByRole('menu', { name: 'New tab' })
    expect(within(menu).getAllByRole('menuitem').map((item) => item.textContent)).toEqual([
      'SessionCtrl N',
      'Profile session',
      'Agent session',
      'Terminal',
      'Browser tab'
    ])
  })

  it('opens a browser tab straight away and closes', async () => {
    const { props } = renderMenu()
    await userEvent.click(screen.getByText('Browser tab'))
    expect(props.onBrowser).toHaveBeenCalledOnce()
    expect(props.onDismiss).toHaveBeenCalledOnce()
  })

  it('offers no profile session when there are no profiles', async () => {
    const { props } = renderMenu({ profiles: [] })
    const item = screen.getByText('Profile session').closest('[role="menuitem"]')!
    expect(item.getAttribute('aria-disabled')).toBe('true')
    await userEvent.click(item)
    expect(screen.queryByRole('menu', { name: 'Start a profile' })).toBeNull()
    expect(props.onDismiss).not.toHaveBeenCalled()
  })

  it('closes on Escape, handing the focus back to the button', async () => {
    const { props } = renderMenu()
    await userEvent.keyboard('{Escape}')
    expect(props.onDismiss).toHaveBeenCalledOnce()
  })
})

describe('NewTabMenu: profile session', () => {
  it('lists the profiles, pinned first, and one click starts one', async () => {
    const { props } = renderMenu()
    await userEvent.click(screen.getByText('Profile session'))
    const menu = screen.getByRole('menu', { name: 'Start a profile' })
    expect(within(menu).getAllByRole('menuitem').map((item) => item.textContent)).toEqual(['Timepiecedev', 'devdev'])
    await userEvent.click(within(menu).getByText('dev', { selector: 'span.truncate' }))
    expect(props.onProfile).toHaveBeenCalledWith(devProfile)
    expect(props.onDismiss).toHaveBeenCalledOnce()
  })
})

describe('NewTabMenu: terminal', () => {
  it('lists the pane’s folder first, then the rest by recency, and one click opens a terminal there', async () => {
    const { props } = renderMenu({ initialPath: dev.path })
    await userEvent.click(screen.getByText('Terminal'))
    const menu = screen.getByRole('menu', { name: 'Open a terminal in' })
    expect(within(menu).getAllByRole('menuitem').map((item) => item.textContent)).toEqual([
      'dev',
      'timepiece',
      'floti',
      'notes'
    ])
    await userEvent.click(within(menu).getByText('floti'))
    expect(props.onTerminal).toHaveBeenCalledWith(floti)
    expect(props.onStart).not.toHaveBeenCalled()
  })

  it('offers no terminal when there are no folders', async () => {
    renderMenu({ projects: [] })
    const item = screen.getByText('Terminal').closest('[role="menuitem"]')!
    expect(item.getAttribute('aria-disabled')).toBe('true')
    await userEvent.click(item)
    expect(screen.queryByRole('menu', { name: 'Open a terminal in' })).toBeNull()
  })
})

describe('NewTabMenu: session', () => {
  it('opens on the folder the pane is about, with the profile most about it, and says what will run', async () => {
    const { props } = renderMenu({ initialPath: timepiece.path })
    const popover = await chooseSession()
    expect(within(popover).getByRole('combobox', { name: 'Folder' })).toHaveProperty('value', timepiece.path)
    expect(within(popover).getByRole('combobox', { name: 'Profile' })).toHaveProperty('value', '2')
    expect(popover.querySelector('[data-launch-sentence]')?.textContent).toBe(
      'Runs claude in ~\\.harness\\dev\\repos\\timepiece with the Timepiece profile, composing dev and timepiece.'
    )
    expect(props.onShowing).toHaveBeenCalledWith([timepiece.path])
  })

  it('opens on the most recent folder when the pane is about none', async () => {
    renderMenu({ initialPath: null })
    const popover = await chooseSession()
    expect(within(popover).getByRole('combobox', { name: 'Folder' })).toHaveProperty('value', timepiece.path)
  })

  it('starts what it shows, never beside, with the profile following the folder until one is chosen', async () => {
    const { props } = renderMenu()
    const popover = await chooseSession()
    await userEvent.selectOptions(within(popover).getByRole('combobox', { name: 'Folder' }), dev.path)
    expect(within(popover).getByRole('combobox', { name: 'Profile' })).toHaveProperty('value', '1')
    await userEvent.selectOptions(within(popover).getByRole('combobox', { name: 'Profile' }), '')
    await userEvent.selectOptions(within(popover).getByRole('combobox', { name: 'Folder' }), floti.path)
    expect(within(popover).getByRole('combobox', { name: 'Profile' })).toHaveProperty('value', '')
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith({
      project: floti,
      profileId: null,
      permissionMode: null,
      resume: null,
      beside: false,
      agent: null,
      // Before the host's backends are read, the launch goes to the default agent CLI.
      backend: 'claude-code',
      chosen: { model: null, effort: null }
    })
  })

  it('starts on Enter from the folder, and carries the profile’s mode', async () => {
    // Claude Code's descriptor has Auto, which the dev profile's mode is.
    const claude = { id: 'claude-code', name: 'Claude Code', models: [], efforts: [], auto: true }
    const { props } = renderMenu({
      initialPath: dev.path,
      agents: { agents: [], bad: [], backends: [claude], folder: '', readOnly: null, shipped: [] }
    })
    const popover = await chooseSession('Claude Code')
    within(popover).getByRole('combobox', { name: 'Folder' }).focus()
    await userEvent.keyboard('{Enter}')
    expect(props.onStart).toHaveBeenCalledWith({
      project: dev,
      profileId: 1,
      permissionMode: 'auto',
      resume: null,
      beside: false,
      agent: null,
      backend: 'claude-code',
      chosen: { model: null, effort: null }
    })
  })

  it('offers the folders worked in last, one click each with the profile each would start with', async () => {
    const { props } = renderMenu()
    const popover = await chooseSession()
    const recent = within(popover).getByRole('list', { name: 'Recent' })
    const rows = within(recent).getAllByRole('button')
    expect(rows.map((row) => row.textContent)).toEqual(['timepieceTimepiece5m', 'floti2h', 'devdev1d'])
    expect(rows[0]!.getAttribute('title')).toContain('with the Timepiece profile')
    await userEvent.click(rows[2]!)
    expect(props.onStart).toHaveBeenCalledWith({
      project: dev,
      profileId: 1,
      permissionMode: 'auto',
      resume: null,
      beside: false,
      // The dev profile names no backend: the default agent CLI.
      backend: 'claude-code'
    })
  })

  it('resumes one of the folder’s conversations from Resume', async () => {
    const payroll = conversation('a1', 'payroll export fix', NOW - 3 * HOUR)
    const { props } = renderMenu({ resumable: new Map([[floti.path.toLowerCase(), [payroll]]]) })
    const popover = await chooseSession()
    await userEvent.click(within(popover).getByRole('button', { name: 'Resume…' }))
    const menu = screen.getByRole('menu', { name: 'Resume a conversation' })
    await userEvent.click(within(menu).getByText('payroll export fix'))
    expect(props.onStart).toHaveBeenCalledWith({
      project: floti,
      profileId: null,
      permissionMode: null,
      resume: payroll,
      beside: false,
      agent: null,
      // A conversation reopens on the backend that ran it.
      backend: 'claude-code',
      chosen: { model: null, effort: null }
    })
  })

  it('has nothing to resume until the folder’s conversations are read, nor where there are none', async () => {
    const { rerender, props } = renderMenu()
    const popover = await chooseSession()
    const resume = within(popover).getByRole('button', { name: 'Resume…' })
    expect(resume).toHaveProperty('disabled', true)
    expect(resume.getAttribute('title')).toBe('Reading the conversations in floti…')
    rerender(<NewTabMenu {...props} resumable={new Map([[floti.path.toLowerCase(), []]])} />)
    expect(resume.getAttribute('title')).toBe('Nothing in floti can be reopened')
  })

  it('says why a launch failed, and closes on Escape', async () => {
    const { props } = renderMenu({ error: 'claude is not on PATH' })
    const popover = await chooseSession()
    expect(within(popover).getByRole('alert').textContent).toBe('claude is not on PATH')
    await userEvent.keyboard('{Escape}')
    expect(props.onDismiss).toHaveBeenCalledOnce()
  })
})

describe('NewTabMenu: more than one host', () => {
  const HOSTS = [
    { id: 'local', name: 'This PC', remote: false },
    { id: 'h-build', name: 'build-box', remote: true }
  ]

  it('names the host it opens on and switches to another, staying open', async () => {
    const onHostChange = vi.fn()
    const { props } = renderMenu({ hosts: HOSTS, host: 'local', onHostChange })
    const menu = screen.getByRole('menu', { name: 'New tab' })
    const choices = within(menu).getAllByRole('menuitemcheckbox')
    expect(choices.map((item) => [item.textContent, item.getAttribute('aria-checked')])).toEqual([
      ['This PC', 'true'],
      ['build-box', 'false']
    ])
    await userEvent.click(within(menu).getByText('build-box'))
    expect(onHostChange).toHaveBeenCalledWith('h-build')
    expect(props.onDismiss).not.toHaveBeenCalled()
    expect(screen.getByRole('menu', { name: 'New tab' })).toBeTruthy()
  })

  it('on build-box, its session popover says so and starts in the folders it is given', async () => {
    const box = project('app', '/srv/app')
    const { props } = renderMenu({ hosts: HOSTS, host: 'h-build', projects: [box], initialPath: null, recency: new Map() })
    const popover = await chooseSession()
    expect(within(popover).getByText('build-box').closest('[data-popover-host]')?.textContent).toBe('on build-box')
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ project: box }))
  })

  it('names no host with only this PC', () => {
    renderMenu({ hosts: [HOSTS[0]!], host: 'local' })
    expect(screen.queryByRole('menuitemcheckbox')).toBeNull()
  })
})

// ---------------------------------------------------------------------------
// Agent session, and the popover's Agent picker (A21, A22)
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
  description: 'Researches a new project with you.',
  models: { 'claude-code': 'opus' },
  efforts: { 'claude-code': 'xhigh' },
  permission: 'plan',
  allowedTools: ['Read'],
  canStart: true
})
const AGENTS: LaunchAgents = {
  agents: [
    launchAgent('docs-writer', { backends: [], listedBackends: ['codex'] }),
    launchAgent('lead', { description: 'Delegates work and keeps Trackr true.' }),
    researchLead
  ],
  bad: [{ name: 'deploy-check', file: 'deploy-check.md', problem: 'permission must be plan', problems: [], hash: null }],
  backends: [{ id: 'claude-code', name: 'Claude Code', models: ['opus', 'sonnet', 'haiku', 'fable'], efforts: ['low', 'medium', 'high', 'xhigh', 'max'], auto: true }],
  folder: '',
  readOnly: null,
  shipped: []
}

describe('NewTabMenu: agent session', () => {
  it('lists the host’s agents with what each is, one that cannot run here disabled with why, and leaves a bad file out', async () => {
    renderMenu({ agents: AGENTS })
    await userEvent.click(screen.getByText('Agent session'))
    const menu = screen.getByRole('menu', { name: 'Start an agent session' })
    expect(menu.textContent).toContain('Agent session in floti')
    const items = within(menu).getAllByRole('menuitem')
    expect(items.map((item) => item.textContent)).toEqual([
      'leadDelegates work and keeps Trackr true.',
      'research-leadResearches a new project with you.',
      'docs-writerRuns only on codex, which This PC does not have.'
    ])
    expect(items[2]!.getAttribute('aria-disabled')).toBe('true')
    expect(menu.textContent).not.toContain('deploy-check')
  })

  it('turns into the session popover with the agent picked, in the pane’s folder, and starts as the agent', async () => {
    const { props } = renderMenu({ agents: AGENTS })
    await userEvent.click(screen.getByText('Agent session'))
    await userEvent.click(screen.getByText('research-lead'))
    const popover = screen.getByRole('dialog', { name: 'New session' })
    const pickers = within(popover).getAllByRole('combobox')
    // Agent sits between Folder and Profile.
    expect(pickers.map((picker) => picker.id.split('-').at(-1))).toEqual(['folder', 'agent', 'profile'])
    expect(within(popover).getByRole('combobox', { name: 'Folder' })).toHaveProperty('value', floti.path)
    expect(within(popover).getByRole('combobox', { name: 'Agent' })).toHaveProperty('value', 'research-lead')
    expect(popover.querySelector('[data-launch-sentence]')?.textContent).toBe(
      'Runs claude in ~\\.harness\\dev\\repos\\floti as the research-lead agent, and --model opus --effort xhigh --permission-mode plan and its tool rules. It can start agents of its own.'
    )
    expect(popover.querySelector('[data-agent-note]')?.textContent).toBe(
      "Its model, effort and permissions are research-lead's; Ctrl+N changes them."
    )
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith({
      project: floti,
      profileId: null,
      permissionMode: 'plan',
      resume: null,
      beside: false,
      agent: 'research-lead',
      backend: 'claude-code',
      chosen: { model: 'opus', effort: 'xhigh' }
    })
  })

  it('is disabled while the host’s agents are being read, saying so, which is not having none', () => {
    renderMenu({ agents: null })
    const item = screen.getByText('Agent session').closest('[role="menuitem"]')!
    expect(item.getAttribute('aria-disabled')).toBe('true')
    expect(item.getAttribute('title')).toBe("Reading This PC's agents…")
  })

  it('is disabled, saying why, when the host has no agents', async () => {
    renderMenu({ agents: { agents: [], bad: [], backends: [], folder: '', readOnly: null, shipped: [] } })
    const item = screen.getByText('Agent session').closest('[role="menuitem"]')!
    expect(item.getAttribute('aria-disabled')).toBe('true')
    expect(item.getAttribute('title')).toBe('This PC has no agents yet.')
    await userEvent.click(item)
    expect(screen.queryByRole('menu', { name: 'Start an agent session' })).toBeNull()
  })

  it('opens the session popover at No agent, and a Recent row starts with No agent', async () => {
    const { props } = renderMenu({ agents: AGENTS })
    const popover = await chooseSession('Claude Code')
    expect(within(popover).getByRole('combobox', { name: 'Agent' })).toHaveProperty('value', '')
    await userEvent.selectOptions(within(popover).getByRole('combobox', { name: 'Agent' }), 'research-lead')
    const recent = within(popover).getByRole('list', { name: 'Recent' })
    await userEvent.click(within(recent).getAllByRole('button')[1]!)
    const started = vi.mocked(props.onStart).mock.calls.at(-1)?.[0]
    expect(started?.project).toBe(floti)
    expect(started?.agent ?? null).toBeNull()
  })
})

// ---------------------------------------------------------------------------
// One session row per agent CLI, and the popover's Backend picker
// ---------------------------------------------------------------------------

const CLAUDE_CODE: InstalledBackend = { id: 'claude-code', name: 'Claude Code', models: ['opus'], efforts: ['high'], auto: true }
const CODEX: InstalledBackend = { id: 'codex', name: 'Codex', models: ['gpt-6'], efforts: ['low', 'high'], auto: false }

function withBackends(...backends: InstalledBackend[]): LaunchAgents {
  return { ...AGENTS, backends }
}

/** What the popover says, its pickers' lists left out: a picker offering Claude Code names no launch. */
function saidBy(popover: HTMLElement): string {
  const copy = popover.cloneNode(true) as HTMLElement
  for (const select of Array.from(copy.querySelectorAll('select'))) select.remove()
  return copy.textContent ?? ''
}

describe('NewTabMenu: one session row per agent CLI', () => {
  it('lists one row with one backend installed, by its name, with Ctrl+N’s hint', () => {
    renderMenu({ agents: withBackends(CLAUDE_CODE) })
    const menu = screen.getByRole('menu', { name: 'New tab' })
    expect(within(menu).getAllByRole('menuitem').map((item) => item.textContent)).toEqual([
      'Claude CodeCtrl N',
      'Profile session',
      'Agent session',
      'Terminal',
      'Browser tab'
    ])
  })

  it('lists a row for each installed backend, the default first with the hint', () => {
    renderMenu({ agents: withBackends(CLAUDE_CODE, CODEX), defaultBackend: 'codex' })
    const items = within(screen.getByRole('menu', { name: 'New tab' })).getAllByRole('menuitem')
    expect(items.slice(0, 2).map((item) => item.textContent)).toEqual(['CodexCtrl N', 'Claude Code'])
    // Each with its agent CLI's brand mark.
    expect(
      items.slice(0, 2).map((item) => item.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark'))
    ).toEqual(['codex', 'claude-code'])
  })

  it('keeps the host’s order, the hint on its first, when the default is not installed', () => {
    renderMenu({ agents: withBackends(CODEX, CLAUDE_CODE), defaultBackend: 'retired-agent' })
    const items = within(screen.getByRole('menu', { name: 'New tab' })).getAllByRole('menuitem')
    expect(items.slice(0, 2).map((item) => item.textContent)).toEqual(['CodexCtrl N', 'Claude Code'])
  })

  it('opens the popover on the backend a row picked, naming it and not Claude Code, and starts there', async () => {
    const { props } = renderMenu({ agents: withBackends(CLAUDE_CODE, CODEX) })
    const popover = await chooseSession('Codex')
    const pickers = within(popover).getAllByRole('combobox')
    // Backend sits between Agent and Profile.
    expect(pickers.map((picker) => picker.id.split('-').at(-1))).toEqual(['folder', 'agent', 'backend', 'profile'])
    expect(within(popover).getByRole('combobox', { name: 'Backend' })).toHaveProperty('value', 'codex')
    // The popover's Backend picker shows the chosen CLI's mark beside its value.
    expect(
      within(popover).getByRole('combobox', { name: 'Backend' }).parentElement?.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark')
    ).toBe('codex')
    expect(popover.querySelector('[data-launch-sentence]')?.textContent).toBe('Runs Codex in ~\\.harness\\dev\\repos\\floti.')
    expect(saidBy(popover).toLowerCase()).not.toContain('claude')
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'codex', agent: null }))
  })

  it('launches on what its Backend picker shows once changed', async () => {
    const { props } = renderMenu({ agents: withBackends(CLAUDE_CODE, CODEX), defaultBackend: 'codex' })
    const popover = await chooseSession('Codex')
    await userEvent.selectOptions(within(popover).getByRole('combobox', { name: 'Backend' }), 'Claude Code')
    expect(popover.querySelector('[data-launch-sentence]')?.textContent).toBe('Runs claude in ~\\.harness\\dev\\repos\\floti.')
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'claude-code' }))
  })

  it('opens on the default from the single Session row while the backends are read, and a Recent row starts on it', async () => {
    const { props } = renderMenu({ agents: null, defaultBackend: 'codex' })
    const popover = await chooseSession()
    expect(within(popover).queryByRole('combobox', { name: 'Backend' })).toBeNull()
    // Unread, Codex has no descriptor to name it: the host's id for it stands in.
    expect(popover.querySelector('[data-launch-sentence]')?.textContent).toBe('Runs codex in ~\\.harness\\dev\\repos\\floti.')
    const recent = within(popover).getByRole('list', { name: 'Recent' })
    const first = within(recent).getAllByRole('button')[0]!
    expect(first.getAttribute('title')?.startsWith('Runs codex in')).toBe(true)
    await userEvent.click(first)
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'codex' }))
  })

  it('opens an agent’s popover on the agent’s backend, not the default', async () => {
    const { props } = renderMenu({ agents: withBackends(CLAUDE_CODE, CODEX), defaultBackend: 'codex' })
    await userEvent.click(screen.getByText('Agent session'))
    await userEvent.click(screen.getByText('lead'))
    const popover = screen.getByRole('dialog', { name: 'New session' })
    // lead runs on Claude Code alone: one backend, no picker.
    expect(within(popover).queryByRole('combobox', { name: 'Backend' })).toBeNull()
    await userEvent.click(within(popover).getByRole('button', { name: 'Start session' }))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ backend: 'claude-code', agent: 'lead' }))
  })

  it('reopens a conversation on the backend that ran it, whatever the default', async () => {
    const payroll = { ...conversation('a1', 'payroll export fix', NOW - 3 * HOUR), backend: 'claude-code' }
    const { props } = renderMenu({
      agents: withBackends(CLAUDE_CODE, CODEX),
      defaultBackend: 'codex',
      resumable: new Map([[floti.path.toLowerCase(), [payroll]]])
    })
    const popover = await chooseSession('Codex')
    await userEvent.click(within(popover).getByRole('button', { name: 'Resume…' }))
    await userEvent.click(within(screen.getByRole('menu', { name: 'Resume a conversation' })).getByText('payroll export fix'))
    expect(props.onStart).toHaveBeenCalledWith(expect.objectContaining({ resume: payroll, backend: 'claude-code' }))
  })
})
