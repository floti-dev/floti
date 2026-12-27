import { fireEvent, render, screen } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { WelcomePane } from './WelcomePane'

it.each([0, 2])('asks what to open with nothing open, with %i projects', (projectCount) => {
  const onAddPanel = vi.fn()
  render(<WelcomePane roots={[]} projectCount={projectCount} onAddRoot={vi.fn()} onNewSession={vi.fn()} onAddPanel={onAddPanel} />)
  fireEvent.click(screen.getByRole('button', { name: 'Add panel' }))
  expect(onAddPanel).toHaveBeenCalledOnce()
})
