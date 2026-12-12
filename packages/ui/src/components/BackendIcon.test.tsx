import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { BackendIcon } from './icons'

const svg = (container: HTMLElement): SVGSVGElement => container.querySelector('svg')!

describe('BackendIcon', () => {
  it('draws Claude’s mark for Claude Code and OpenAI’s for Codex, as one path filled with the text’s colour', () => {
    const claude = svg(render(<BackendIcon backend="claude-code" />).container)
    const codex = svg(render(<BackendIcon backend="codex" />).container)

    expect(claude.getAttribute('data-backend-mark')).toBe('claude-code')
    expect(codex.getAttribute('data-backend-mark')).toBe('codex')
    for (const mark of [claude, codex]) {
      expect(mark.getAttribute('fill')).toBe('currentColor')
      expect(mark.getAttribute('viewBox')).toBe('0 0 24 24')
      expect(mark.querySelectorAll('path')).toHaveLength(1)
      // No colour of its own: the theme's token colours it.
      expect(mark.innerHTML).not.toMatch(/#[0-9a-f]{3,8}/i)
    }
    expect(claude.querySelector('path')!.getAttribute('d')).not.toBe(codex.querySelector('path')!.getAttribute('d'))
  })

  it('draws the generic agent icon for a backend with no mark, the plain backend and none named', () => {
    for (const backend of ['other-agent', 'shell', null, undefined]) {
      const { container, unmount } = render(<BackendIcon backend={backend} />)
      expect(svg(container).getAttribute('data-backend-mark')).toBe('generic')
      unmount()
    }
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
    expect(screen.getByRole('img', { name: 'Plain tab' })).toBeTruthy()
  })
})
