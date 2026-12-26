import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { TabBar, type Tab } from './TabBar'

/** Which agent CLI a session tab runs on: its brand mark, before the state dot. */

function renderBar(tabs: Tab[]): void {
  render(
    <TabBar
      tabs={tabs}
      activeId={tabs[0]?.id ?? null}
      focused
      onActivate={vi.fn()}
      onClose={vi.fn()}
      onMove={vi.fn()}
      onRename={vi.fn()}
    />
  )
}

const markOf = (name: string): Element | null =>
  screen.getByRole('tab', { name }).querySelector('[data-tab-backend]')

describe('TabBar backend marks', () => {
  it('draws each session tab’s backend mark beside its state dot: Claude’s, OpenAI’s, and the generic agent icon otherwise', () => {
    renderBar([
      { id: 'session:1', title: 'api', indicator: 'busy', backend: 'claude-code' },
      { id: 'session:2', title: 'port', indicator: 'idle', backend: 'codex' },
      { id: 'session:3', title: 'later', indicator: 'idle', backend: 'other-agent' },
      { id: 'session:4', title: 'older', indicator: 'idle', backend: null }
    ])
    expect(markOf('api, working, on Claude Code')?.getAttribute('data-backend-mark')).toBe('claude-code')
    expect(markOf('port, ready, on Codex')?.getAttribute('data-backend-mark')).toBe('codex')
    expect(markOf('later, ready, on other-agent')?.getAttribute('data-backend-mark')).toBe('generic')
    // A tab whose host did not say draws the generic icon and names no CLI.
    expect(markOf('older, ready')?.getAttribute('data-backend-mark')).toBe('generic')
    // The status signal stays: the state's mark follows the backend's.
    const mark = markOf('api, working, on Claude Code')!
    expect(mark.nextElementSibling?.querySelector('[data-state-mark="busy"]')).not.toBeNull()
    // In the theme's colours: a text token, never a colour of its own.
    expect(mark.getAttribute('fill')).toBe('currentColor')
    expect(mark.getAttribute('class')).toMatch(/\btext-fg(-muted)?\b/)
  })

  it('names the backend in the tab’s hover text, after its own', () => {
    renderBar([
      { id: 'session:1', title: 'port', indicator: 'idle', backend: 'codex', hint: 'port · C:\\work\\shop' },
      { id: 'session:2', title: 'api', indicator: 'idle', backend: 'claude-code', away: true }
    ])
    expect(screen.getByRole('tab', { name: 'port, ready, on Codex' }).getAttribute('title')).toBe(
      'port · C:\\work\\shop\nRuns on Codex'
    )
    expect(screen.getByRole('tab', { name: 'api, connection lost, on Claude Code' }).getAttribute('title')).toBe(
      'Runs on Claude Code'
    )
  })

  it('keeps a command child’s glyph and a tab with no session’s icon as they are', () => {
    renderBar([
      { id: 'session:1', title: 'tests', indicator: 'running', command: true, stateWord: 'running', backend: 'shell' },
      { id: 'terminal:1', title: 'shell', icon: <svg data-own-icon /> }
    ])
    expect(screen.getByRole('tab', { name: 'tests, running' }).querySelector('[data-tab-backend]')).toBeNull()
    expect(screen.getByRole('tab', { name: 'tests, running' }).querySelector('[data-tab-command]')).not.toBeNull()
    const plain = screen.getAllByRole('tab').find((tab) => tab.textContent === 'shell')!
    expect(plain.querySelector('[data-tab-backend]')).toBeNull()
    expect(plain.querySelector('[data-own-icon]')).not.toBeNull()
  })
})
