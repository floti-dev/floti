import { fireEvent, render, screen, within } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { EMPTY_INVENTORY, type BackendInventory, type ClaudeInventory, type Project } from '@floti/core/types'
import { ProjectPane } from './ProjectPane'
import { agentCliName } from './icons'

const project = (hasClaudeDir: boolean, inventory: Partial<ClaudeInventory>): Project => ({
  path: 'C:\\work\\hub',
  name: 'hub',
  kind: 'workspace',
  workspacePath: null,
  hasClaudeDir,
  inventory: { ...EMPTY_INVENTORY, ...inventory },
  git: null
})

function renderPane(shown: Project) {
  render(<ProjectPane project={shown} onReveal={vi.fn()} onLaunch={vi.fn()} />)
}

/** Each line of the Configuration panel, with whether it reads present. */
function configuration(): string[] {
  const panel = screen.getByText('Configuration').closest('section') ?? document.body
  return within(panel)
    .getAllByRole('listitem')
    .map((item) => item.textContent ?? '')
}

/** The count beside a stat's label in the contribution panel. */
function stat(label: string): string | null {
  return screen.getByText(label).parentElement?.textContent?.replace(label, '') ?? null
}

it('opens a terminal and Files on the project, and has no button for what cannot be opened', () => {
  const [onOpenTerminal, onOpenFiles] = [vi.fn(), vi.fn()]
  const shown = project(true, {})
  const { unmount } = render(<ProjectPane project={shown} onReveal={vi.fn()} onLaunch={vi.fn()} onOpenTerminal={onOpenTerminal} onOpenFiles={onOpenFiles} />)
  fireEvent.click(screen.getByRole('button', { name: 'Terminal' }))
  fireEvent.click(screen.getByRole('button', { name: 'Files' }))
  expect(onOpenTerminal).toHaveBeenCalledOnce()
  expect(onOpenFiles).toHaveBeenCalledOnce()
  unmount()
  renderPane(shown)
  expect(screen.queryByRole('button', { name: 'Files' })).toBeNull()
})

describe('ProjectPane - a workspace in either shape, from a host before protocol 4.11', () => {
  it('names AGENTS.md and .agents/ and counts their skills, as it does CLAUDE.md and .claude/', () => {
    renderPane(project(false, { agentsMd: true, agentsDir: true, skills: 2 }))
    expect(configuration()).toEqual([
      '.claude/absent',
      'CLAUDE.mdabsent',
      '.agents/present',
      'AGENTS.mdpresent',
      'settings.jsonabsent',
      'hooks/absent',
      '.mcp.jsonabsent'
    ])
    expect(stat('skills')).toBe('2')
    expect(screen.queryByText(/nothing here to load/)).toBeNull()
  })

  it('shows a folder in Claude’s shape as it always has, with no line for the shared shape', () => {
    renderPane(project(true, { claudeMd: true, skills: 2 }))
    expect(configuration()).toEqual([
      '.claude/present',
      'CLAUDE.mdpresent',
      'settings.jsonabsent',
      'hooks/absent',
      '.mcp.jsonabsent'
    ])
    expect(stat('skills')).toBe('2')
  })
})

const CLAUDE: BackendInventory = {
  backend: 'claude-code',
  files: ['.claude/', 'CLAUDE.md', '.mcp.json'],
  skills: 3,
  commands: 5,
  agents: 1
}
const CODEX: BackendInventory = {
  backend: 'codex',
  files: ['AGENTS.md', '.agents/'],
  skills: 2,
  commands: null,
  agents: null
}

/** The Configuration panel's groups: each agent CLI's name and its lines. */
function groups(): { name: string; lines: string[] }[] {
  const panel = screen.getByText('Configuration').closest('section') ?? document.body
  return Array.from(panel.querySelectorAll<HTMLElement>('[data-project-backend]')).map((group) => ({
    name: group.firstElementChild?.textContent ?? '',
    lines: within(group)
      .getAllByRole('listitem')
      .map((item) => item.textContent ?? '')
  }))
}

/** Each agent CLI's counts in the contribution panel, as `label value` pairs. */
function contribution(backend: string): string[] {
  const group = document.querySelector(`[data-contribution-backend="${backend}"]`)
  if (group === null) return []
  return Array.from(group.querySelectorAll('dl > div')).map(
    (stat) => `${stat.querySelector('dt')?.textContent ?? ''} ${stat.querySelector('dd')?.textContent ?? ''}`
  )
}

describe('ProjectPane - what each agent CLI keeps in the folder', () => {
  it('shows a Codex project its own files and counts, with no .claude or CLAUDE.md lines', () => {
    renderPane(project(false, { agentsMd: true, agentsDir: true, skills: 2, backends: [CODEX] }))
    expect(groups()).toEqual([{ name: 'Codex', lines: ['AGENTS.mdpresent', '.agents/present'] }])
    expect(screen.queryByText('.claude/')).toBeNull()
    expect(screen.queryByText('CLAUDE.md')).toBeNull()
    // Codex takes skills from a project, and no commands or subagents.
    expect(contribution('codex')).toEqual(['skills 2'])
    // One CLI counted: no heading over its numbers.
    expect(screen.getAllByText('Codex')).toHaveLength(1)
  })

  it('shows a Claude Code project its own files and counts', () => {
    renderPane(project(true, { claudeMd: true, skills: 3, commands: 5, agents: 1, backends: [CLAUDE] }))
    expect(groups()).toEqual([
      { name: 'Claude Code', lines: ['.claude/present', 'CLAUDE.mdpresent', '.mcp.jsonpresent'] }
    ])
    expect(contribution('claude-code')).toEqual(['skills 3', 'roles 1', 'commands 5'])
  })

  it('shows a folder holding both as one group for each, in the host’s order, each counted under its name', () => {
    renderPane(project(true, { claudeMd: true, agentsMd: true, backends: [CLAUDE, CODEX] }))
    expect(groups().map((group) => group.name)).toEqual(['Claude Code', 'Codex'])
    expect(contribution('claude-code')).toEqual(['skills 3', 'roles 1', 'commands 5'])
    expect(contribution('codex')).toEqual(['skills 2'])
    // Named over its numbers too, once in each panel.
    expect(screen.getAllByText('Codex')).toHaveLength(2)
  })

  it('marks the files Codex and Antigravity both keep as shared, and GEMINI.md as Antigravity’s alone', () => {
    const AGY: BackendInventory = {
      backend: 'antigravity',
      files: ['AGENTS.md', 'GEMINI.md', '.agents/'],
      skills: 2,
      commands: null,
      agents: null
    }
    // Whatever Floti calls it: its name is the agent's own marks' to give.
    const agy = agentCliName('antigravity')
    renderPane(project(false, { agentsMd: true, agentsDir: true, backends: [CODEX, AGY] }))
    expect(groups()).toEqual([
      {
        name: 'Codex',
        lines: [`AGENTS.mdshared with ${agy}present`, `.agents/shared with ${agy}present`]
      },
      {
        name: agy,
        lines: ['AGENTS.mdshared with Codexpresent', 'GEMINI.mdpresent', '.agents/shared with Codexpresent']
      }
    ])
    expect(contribution('antigravity')).toEqual(['skills 2'])
  })

  it('marks nothing as shared where one agent CLI keeps the folder', () => {
    renderPane(project(false, { agentsMd: true, agentsDir: true, backends: [CODEX] }))
    expect(screen.queryByText(/shared with/)).toBeNull()
  })

  it('says no agent CLI keeps anything in a folder with none of their files', () => {
    renderPane(project(false, { backends: [] }))
    expect(screen.getByText('No program has configuration here.')).toBeTruthy()
    expect(screen.getByText(/nothing here to load/)).toBeTruthy()
    expect(screen.queryByText('skills')).toBeNull()
  })
})
