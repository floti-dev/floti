import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { VersionBanner, type VersionBannerProps } from './VersionBanner'

const banner = (over: Partial<VersionBannerProps>): void => {
  render(<VersionBanner kind="missing" name="Claude Code" onDismiss={vi.fn()} onLocate={vi.fn()} {...over} />)
}

describe('VersionBanner', () => {
  it('offers Locate only when claude is missing', () => {
    banner({ kind: 'missing' })
    expect(screen.getByRole('button', { name: 'Locate Claude Code…' })).toBeTruthy()
    expect(screen.getByText(/could not find/)).toBeTruthy()
  })

  it('offers no Locate when claude did not answer', () => {
    banner({ kind: 'unanswered', error: 'claude --version timed out' })
    expect(screen.queryByRole('button', { name: 'Locate Claude Code…' })).toBeNull()
    expect(screen.getByText('claude --version timed out')).toBeTruthy()
  })
})
