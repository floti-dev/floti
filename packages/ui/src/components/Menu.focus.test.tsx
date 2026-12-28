import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useRef, useState, type JSX } from 'react'
import { expect, it, vi } from 'vitest'
import { usePopup } from '../lib/popup'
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

it('of a field, leaves the keyboard there and the popup the field is in open', async () => {
  const closed = vi.fn()
  const chosen = vi.fn()
  function Popup(): JSX.Element {
    const ref = useRef<HTMLDivElement>(null)
    const [at] = useState({ x: 0, y: 0 })
    usePopup({ ref, at, onDismiss: closed })
    return (
      <div ref={ref}>
        <textarea autoFocus aria-label="Changes" />
      </div>
    )
  }
  render(
    <>
      <Popup />
      <Menu label="Text" at={{ x: 0, y: 0 }} ofField entries={[{ kind: 'item', id: 'paste', label: 'Paste' }]} onSelect={chosen} onDismiss={() => undefined} />
    </>
  )
  await userEvent.click(screen.getByRole('menuitem', { name: 'Paste' }))
  expect(chosen).toHaveBeenCalledWith('paste')
  expect(closed).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Changes' }))
})
