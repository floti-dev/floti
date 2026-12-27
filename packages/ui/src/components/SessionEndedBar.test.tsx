import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { formatDuration, SessionEndedBar } from './SessionEndedBar'

describe('SessionEndedBar', () => {
  it('says the session ended, and for how long it ran, and offers the close rather than doing it', async () => {
    const onClose = vi.fn()
    render(<SessionEndedBar exitCode={0} durationMs={65_000} onClose={onClose} />)
    const bar = screen.getByRole('status', { name: 'Session ended' })
    expect(bar.textContent).toContain('Session ended')
    expect(bar.textContent).toContain('after 1m 5s')
    expect(onClose).not.toHaveBeenCalled()

    await userEvent.click(screen.getByRole('button', { name: 'Close panel' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('names the code of a session that failed', () => {
    render(<SessionEndedBar exitCode={3} durationMs={null} onClose={vi.fn()} />)
    expect(screen.getByRole('status').textContent).toBe('Session exited with code 3Close panel')
  })

  it('gives a wrapped exit code as the system reports it, in danger', () => {
    render(<SessionEndedBar exitCode={-1073741819} durationMs={null} onClose={vi.fn()} />)
    const bar = screen.getByRole('status')
    expect(bar.textContent).toBe('Session exited with code -1073741819Close panel')
    expect(bar.textContent).not.toContain('2147483647')
    expect(bar.className).toContain('text-danger')
  })

  it('stands on an opaque surface, so a light theme does not show the terminal\'s dark ground through it', () => {
    const { rerender } = render(<SessionEndedBar exitCode={5} durationMs={null} onClose={vi.fn()} />)
    const failed = screen.getByRole('status').className
    expect(failed).toContain('bg-surface ')
    expect(failed).toContain('text-danger')
    rerender(
      <SessionEndedBar
        exitCode={null}
        durationMs={null}
        onClose={vi.fn()}
        lost={{ hostName: 'this PC’s host', restoreReady: false, onRestore: vi.fn() }}
      />
    )
    const lost = screen.getByRole('status', { name: 'Session lost' }).className
    expect(lost).toContain('bg-surface ')
    expect(lost).toContain('text-warn')
  })

  it('says a session the host ended was stopped, in the ended tone, whatever number the system gave its termination', () => {
    render(<SessionEndedBar exitCode={2147483647} durationMs={4_000} onClose={vi.fn()} stopped />)
    const bar = screen.getByRole('status')
    expect(bar.textContent).toBe('Stoppedafter 4sClose panel')
    expect(bar.textContent).not.toContain('Session exited with code')
    expect(bar.className).toContain('border-border')
    expect(bar.className).toContain('bg-surface')
    expect(bar.className).toContain('text-fg-muted')
    expect(bar.className).not.toContain('danger')
    expect(bar.querySelector('[data-state-mark]')?.getAttribute('data-state-mark')).toBe('ended')
  })

  it('says who stopped a session, in the muted ended tone, and never its exit code', () => {
    for (const stoppedBy of ['Stopped by lead', 'Stopped', 'Stopped by Floti']) {
      const { unmount } = render(
        <SessionEndedBar exitCode={1} durationMs={4_000} onClose={vi.fn()} stoppedBy={stoppedBy} />
      )
      const bar = screen.getByRole('status')
      expect(bar.textContent).toBe(`${stoppedBy}after 4sClose panel`)
      expect(bar.textContent).not.toContain('code')
      expect(bar.className).toContain('bg-surface')
      expect(bar.className).toContain('text-fg-muted')
      expect(bar.className).not.toContain('danger')
      expect(bar.querySelector('[data-state-mark]')?.getAttribute('data-state-mark')).toBe('ended')
      unmount()
    }
  })

  it('still names the code of a program that exited by itself with one other than 0', () => {
    render(<SessionEndedBar exitCode={2} durationMs={null} onClose={vi.fn()} />)
    const bar = screen.getByRole('status')
    expect(bar.textContent).toBe('Session exited with code 2Close panel')
    expect(bar.className).toContain('text-danger')
  })

  it('says only that it ended when no exit code was observed', () => {
    render(<SessionEndedBar exitCode={null} durationMs={800} onClose={vi.fn()} />)
    expect(screen.getByRole('status').textContent).toBe('Session endedafter 800msClose panel')
  })

  it('says a session lost with its host was lost, and offers Restore beside Close panel once the host offers it back', async () => {
    const onRestore = vi.fn()
    const onClose = vi.fn()
    const { rerender } = render(
      <SessionEndedBar
        exitCode={null}
        durationMs={null}
        onClose={onClose}
        lost={{ hostName: 'this PC’s host', restoreReady: false, onRestore }}
      />
    )
    const bar = screen.getByRole('status')
    expect(bar.textContent).toBe('Session lost on this PC’s hostResumeClose panel')
    // Not yet offered: the host has not come back.
    expect(screen.getByRole('button', { name: 'Resume' })).toHaveProperty('disabled', true)

    rerender(
      <SessionEndedBar
        exitCode={null}
        durationMs={null}
        onClose={onClose}
        lost={{ hostName: 'this PC’s host', restoreReady: true, onRestore }}
      />
    )
    await userEvent.click(screen.getByRole('button', { name: 'Resume' }))
    expect(onRestore).toHaveBeenCalledTimes(1)
    await userEvent.click(screen.getByRole('button', { name: 'Close panel' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('offers Resume beside the close, once at a time, and says why it was refused', async () => {
    const resume = { onResume: vi.fn(), busy: false, refused: null }
    const bar = (more: object = {}) => (
      <SessionEndedBar exitCode={3} durationMs={4_000} onClose={vi.fn()} resume={{ ...resume, ...more }} />
    )
    const { rerender } = render(bar())
    expect(screen.getByRole('status').textContent).toBe('Session exited with code 3after 4sResumeClose panel')
    await userEvent.click(screen.getByRole('button', { name: 'Resume' }))
    expect(resume.onResume).toHaveBeenCalledTimes(1)

    rerender(bar({ busy: true }))
    expect(screen.getByRole('button', { name: 'Resume' })).toHaveProperty('disabled', true)
    rerender(bar({ refused: 'Its folder is gone.' }))
    expect(screen.getByText('Its folder is gone.').className).toContain('text-danger')
    expect(screen.getByRole('button', { name: 'Resume' })).toHaveProperty('disabled', false)
  })

  it('rounds a duration to the coarsest unit that still says something', () => {
    expect(formatDuration(-5)).toBe('0ms')
    expect(formatDuration(999)).toBe('999ms')
    expect(formatDuration(1_400)).toBe('1s')
    expect(formatDuration(59_400)).toBe('59s')
    expect(formatDuration(60_000)).toBe('1m 0s')
    expect(formatDuration(3_599_000)).toBe('59m 59s')
    expect(formatDuration(3_600_000)).toBe('1h 00m')
    expect(formatDuration(5 * 3_600_000 + 7 * 60_000)).toBe('5h 07m')
  })
})
