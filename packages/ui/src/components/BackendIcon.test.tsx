import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { agentCliName, BackendIcon } from './icons'

const svg = (container: HTMLElement): SVGSVGElement => container.querySelector('svg')!

describe('BackendIcon', () => {
  it('draws Claude’s mark for Claude Code and OpenAI’s for Codex, as one path in the program’s colour', () => {
    const claude = svg(render(<BackendIcon backend="claude-code" />).container)
    const codex = svg(render(<BackendIcon backend="codex" />).container)

    expect(claude.getAttribute('data-backend-mark')).toBe('claude-code')
    expect(codex.getAttribute('data-backend-mark')).toBe('codex')
    for (const mark of [claude, codex]) {
      expect(mark.getAttribute('viewBox')).toBe('0 0 24 24')
      expect(mark.querySelectorAll('path')).toHaveLength(1)
      // Its colour is the theme's to give, and none is written in the mark.
      expect(mark.innerHTML).not.toMatch(/#[0-9a-f]{3,8}/i)
    }
    expect(claude.getAttribute('fill')).toBe('var(--floti-mark-claude-code, var(--floti-fg))')
    expect(codex.getAttribute('fill')).toBe('var(--floti-mark-codex, var(--floti-fg))')
    expect(claude.querySelector('path')!.getAttribute('d')).not.toBe(codex.querySelector('path')!.getAttribute('d'))
  })

  it('draws the generic agent icon for a backend with no mark, the plain backend and none named', () => {
    for (const backend of ['other-agent', 'shell', null, undefined]) {
      const { container, unmount } = render(<BackendIcon backend={backend} />)
      expect(svg(container).getAttribute('data-backend-mark')).toBe('generic')
      unmount()
    }
  })

  it.each([
    ['antigravity', 'Antigravity'],
    ['pi', 'Pi'],
    ['opencode', 'OpenCode']
  ])('draws the own mark of %s, on its own viewBox, named by its name', (backend, name) => {
    const { container } = render(<BackendIcon backend={backend} labelled />)
    expect(svg(container).getAttribute('data-backend-mark')).toBe(backend)
    expect(svg(container).getAttribute('fill')).toBe(`var(--floti-mark-${backend}, var(--floti-fg))`)
    expect(svg(container).getAttribute('viewBox')).not.toBe('0 0 24 24')
    expect(svg(container).querySelectorAll('path')).toHaveLength(1)
    expect(svg(container).getAttribute('aria-label')).toBe(name)
    expect(agentCliName(backend)).toBe(name)
  })

  it('draws no mark for an id that names a property of every object', () => {
    for (const backend of ['constructor', 'toString', '__proto__', 'hasOwnProperty']) {
      const { container, unmount } = render(<BackendIcon backend={backend} labelled />)
      expect(svg(container).getAttribute('data-backend-mark')).toBe('generic')
      expect(svg(container).getAttribute('aria-label')).toBe(backend)
      unmount()
    }
  })

  it('names Codex and Claude Code by their names, and any other backend as the host does', () => {
    expect(agentCliName('codex')).toBe('Codex')
    expect(agentCliName('claude-code')).toBe('Claude Code')
    expect(agentCliName('shell')).toBe('Terminal')
    expect(agentCliName('other-agent')).toBe('other-agent')
  })

  it('takes the text’s colour on a main button', () => {
    const { container } = render(<BackendIcon backend="codex" asText />)
    expect(svg(container).getAttribute('fill')).toBe('currentColor')
  })

  it('knows a backend id in any case', () => {
    const { container } = render(<BackendIcon backend="Codex" />)
    expect(svg(container).getAttribute('data-backend-mark')).toBe('codex')
  })

  it('is hidden from assistive technology unless labelled, and then announces the backend’s name', () => {
    const { container } = render(<BackendIcon backend="claude-code" />)
    expect(svg(container).getAttribute('aria-hidden')).toBe('true')
    expect(screen.queryByRole('img')).toBeNull()

    render(<BackendIcon backend="claude-code" labelled />)
    render(<BackendIcon backend="shell" labelled />)
    expect(screen.getByRole('img', { name: 'Claude Code' })).toBeTruthy()
    expect(screen.getByRole('img', { name: 'Terminal' })).toBeTruthy()
  })
})
