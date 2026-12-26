import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { IconButton } from './IconButton'

describe('IconButton', () => {
  it('says its name under the pointer, or what it is given, or nothing', () => {
    const { rerender } = render(<IconButton label="Close" />)
    const button = screen.getByRole('button', { name: 'Close' })
    expect(button.getAttribute('title')).toBe('Close')
    rerender(<IconButton label="Close" title="Close until the next launch" />)
    expect(button.getAttribute('title')).toBe('Close until the next launch')
    rerender(<IconButton label="Close" title={null} />)
    expect(button.hasAttribute('title')).toBe(false)
  })
})
