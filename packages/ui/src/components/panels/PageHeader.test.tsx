import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { PageHeader } from './PageHeader'

it('names the page, says what is known of it, and closes it', async () => {
  const onClose = vi.fn()
  render(<PageHeader name="floti" icon={null} facts={['build-box', '/work']} onClose={onClose} />)
  screen.getByRole('heading', { name: 'floti' })
  screen.getByText('build-box · /work')
  await userEvent.click(screen.getByRole('button', { name: /Close/ }))
  expect(onClose).toHaveBeenCalledOnce()
})
