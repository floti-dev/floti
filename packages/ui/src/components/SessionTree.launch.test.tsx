import { fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { EMPTY_INVENTORY, type DiscoveryResult, type InstalledBackend, type Project } from '@floti/core/types'
import { SessionTree, type SessionTreeProps } from './SessionTree'

/**
 * A project's `+` in the tree: a click starts the default agent CLI, and its
 * right-click menu, only with more than one installed, starts any of them.
 */

const SHOP = 'C:\\work\\shop'

const project: Project = {
  path: SHOP,
  name: 'shop',
  kind: 'repo',
  workspacePath: null,
  hasClaudeDir: false,
  inventory: EMPTY_INVENTORY,
  git: null
}

const DISCOVERY: DiscoveryResult = {
  roots: ['C:\\work'],
  workspaces: [],
  projects: [project],
  errors: [],
  scannedAt: '2026-12-11T00:00:00.000Z',
  durationMs: 1
}

const CLAUDE_CODE: InstalledBackend = { id: 'claude-code', name: 'Claude Code', models: [], efforts: [], auto: true }
const CODEX: InstalledBackend = { id: 'codex', name: 'Codex', models: [], efforts: [], auto: false }

function renderTree(launchBackends: readonly InstalledBackend[]): SessionTreeProps {
  const props: SessionTreeProps = {
    discovery: DISCOVERY,
    scanning: false,
    selectedPath: null,
    pinnedPaths: [],
    onTogglePin: vi.fn(),
    sessionsByPath: new Map(),
    elsewhere: [],
    onSelect: vi.fn(),
    onLaunch: vi.fn(),
    launchBackends,
    onLaunchOn: vi.fn(),
    launchingPath: null,
    onOpenSession: vi.fn(),
    onNewSession: vi.fn()
  }
  render(<SessionTree {...props} />)
  return props
}

const plus = (): HTMLElement => screen.getByRole('button', { name: 'Start a session in shop' })

describe('SessionTree project +', () => {
  it('starts the default agent CLI on a click, naming none', async () => {
    const props = renderTree([CODEX, CLAUDE_CODE])
    await userEvent.click(plus())
    expect(props.onLaunch).toHaveBeenCalledWith(project)
    expect(props.onLaunchOn).not.toHaveBeenCalled()
  })

  it('lists Start <CLI> for each installed CLI on a right-click, with its mark, and starts the one picked', async () => {
    const props = renderTree([CODEX, CLAUDE_CODE])
    fireEvent.contextMenu(plus())

    const menu = screen.getByRole('menu', { name: 'Start a session in shop' })
    const items = within(menu).getAllByRole('menuitem')
    expect(items.map((item) => item.textContent)).toEqual(['Start Codex', 'Start Claude Code'])
    expect(items.map((item) => item.querySelector('[data-backend-mark]')?.getAttribute('data-backend-mark'))).toEqual([
      'codex',
      'claude-code'
    ])

    await userEvent.click(items[1]!)
    expect(props.onLaunchOn).toHaveBeenCalledWith(project, 'claude-code')
    expect(props.onLaunch).not.toHaveBeenCalled()
  })

  it('offers no choice with one CLI installed', () => {
    renderTree([CLAUDE_CODE])
    expect(plus().getAttribute('aria-haspopup')).toBeNull()
    fireEvent.contextMenu(plus())
    expect(screen.queryByRole('menu')).toBeNull()
  })
})
