import { render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { EMPTY_INVENTORY, type InstalledBackend, type Project } from '@floti/core/types'
import { ProjectPane } from './ProjectPane'

/**
 * The project page's Start: the main part starts and names the agent CLI a
 * start that names none runs on, and the chevron, only with more than one
 * installed, starts any other.
 */

const PROJECT: Project = {
  path: 'C:\\work\\shop',
  name: 'shop',
  kind: 'repo',
  workspacePath: null,
  hasClaudeDir: false,
  inventory: EMPTY_INVENTORY,
  git: null
}

const CLAUDE_CODE: InstalledBackend = { id: 'claude-code', name: 'Claude Code', models: [], efforts: [], auto: true }
const CODEX: InstalledBackend = { id: 'codex', name: 'Codex', models: [], efforts: [], auto: false }

function renderPane(backends?: readonly InstalledBackend[]) {
  const onLaunch = vi.fn()
  const onLaunchOn = vi.fn()
  render(<ProjectPane project={PROJECT} onLaunch={onLaunch} backends={backends} onLaunchOn={onLaunchOn} />)
  return { onLaunch, onLaunchOn }
}

describe('ProjectPane Start', () => {
  it('names the default agent CLI with its mark and starts a session naming no CLI, so the host’s order applies', async () => {
    const { onLaunch, onLaunchOn } = renderPane([CODEX, CLAUDE_CODE])
    const start = screen.getByRole('button', { name: 'Start Codex here' })
    expect(start.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark')).toBe('codex')
    expect(screen.getByText('Runs Codex with this folder as the working directory.')).toBeTruthy()

    await userEvent.click(start)
    expect(onLaunch).toHaveBeenCalledWith(PROJECT)
    expect(onLaunchOn).not.toHaveBeenCalled()
  })

  it('lists each installed CLI with its mark under the chevron, and starts the one picked by name', async () => {
    const { onLaunch, onLaunchOn } = renderPane([CODEX, CLAUDE_CODE])
    await userEvent.click(screen.getByRole('button', { name: 'Start a session on another agent CLI' }))

    const menu = screen.getByRole('menu', { name: 'Start a session on' })
    const items = within(menu).getAllByRole('menuitem')
    expect(items.map((item) => item.textContent)).toEqual(['Codex', 'Claude Code'])
    expect(items.map((item) => item.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark'))).toEqual([
      'codex',
      'claude-code'
    ])

    await userEvent.click(items[1]!)
    expect(onLaunchOn).toHaveBeenCalledWith(PROJECT, 'claude-code')
    expect(onLaunch).not.toHaveBeenCalled()
    expect(screen.queryByRole('menu')).toBeNull()
  })

  it('has no chevron and no list with one CLI installed', () => {
    renderPane([CLAUDE_CODE])
    expect(screen.getByRole('button', { name: 'Start Claude Code here' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Start a session on another agent CLI' })).toBeNull()
  })

  it('names no CLI and offers no choice while the host’s CLIs are not read', () => {
    renderPane()
    expect(screen.getByRole('button', { name: 'Start session here' })).toBeTruthy()
    expect(screen.queryByRole('button', { name: 'Start a session on another agent CLI' })).toBeNull()
  })
})
