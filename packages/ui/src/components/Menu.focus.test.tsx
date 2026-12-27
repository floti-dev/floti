import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState, type JSX } from 'react'
import { expect, it } from 'vitest'
import { Menu } from './Menu'
import { Overlay } from './Overlay'

function Window(): JSX.Element {
  const [shows, setShows] = useState<'menu' | 'dialog' | null>(null)
  return (
    <>
      <button type="button" onClick={() => setShows('menu')}>
        Open
      </button>
      {shows === 'menu' && (
        <Menu
          label="Things"
          at={{ below: new DOMRect(0, 0, 10, 10) }}
          entries={[{ kind: 'item', id: 'find', label: 'Find' }]}
          onSelect={() => setShows('dialog')}
          onDismiss={() => setShows((now) => (now === 'menu' ? null : now))}
        />
      )}
      {shows === 'dialog' && (
        <Overlay onDismiss={() => setShows(null)}>
          <input autoFocus aria-label="Name" />
        </Overlay>
      )}
    </>
  )
}

it('gives the keyboard back as it closes, but not out of a dialog one of its rows opened', async () => {
  render(<Window />)
  const open = screen.getByRole('button', { name: 'Open' })
  await userEvent.click(open)
  await userEvent.keyboard('{Escape}')
  expect(document.activeElement).toBe(open)
  await userEvent.click(open)
  await userEvent.click(screen.getByRole('menuitem', { name: 'Find' }))
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Name' }))
})
