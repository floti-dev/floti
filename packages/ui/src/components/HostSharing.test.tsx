import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { HostSharingSettings } from './HostSharing'

it('says who can open a page and that the name becomes public, and switches it on', async () => {
  const onChange = vi.fn(async () => 'The disk is full.')
  render(<HostSharingSettings name="build-box" sharing={{ on: false, problem: null, onChange }} />)
  expect(screen.getByText(/Anyone on your tailnet can open them. You and agents can also make public links/).textContent).toContain(
    'name becomes public'
  )
  await userEvent.click(screen.getByRole('switch', { name: 'Share web pages, on build-box' }))
  expect(onChange).toHaveBeenCalledWith(true)
  expect((await screen.findByRole('alert')).textContent).toBe('The change was not saved: The disk is full.')
})

it('says what is in its way only while it is on', () => {
  const problem = 'HTTPS is off in your tailnet.'
  const sharing = { on: true, problem, onChange: async () => null }
  const { rerender } = render(<HostSharingSettings name="This PC" sharing={sharing} />)
  expect(screen.getByText(problem)).toBeTruthy()
  rerender(<HostSharingSettings name="This PC" sharing={{ ...sharing, on: false }} />)
  expect(screen.queryByText(problem)).toBeNull()
})
