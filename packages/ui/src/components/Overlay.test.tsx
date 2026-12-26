import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { Overlay } from './Overlay'

afterEach(cleanup)

const button = (name: string): HTMLElement => screen.getByRole('button', { name })
/** Presses Tab where the focus is, and says whether the browser is still to move it. */
const tab = (shiftKey = false): boolean => fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Tab', shiftKey })

it('Tab goes round inside the overlay, both ways, and never to the page behind', () => {
  render(
    <>
      <button>Behind</button>
      <Overlay onDismiss={vi.fn()}>
        <button>Cancel</button>
        <button>End session</button>
        <button disabled>Later</button>
      </Overlay>
    </>
  )
  button('End session').focus()
  expect(tab()).toBe(false)
  expect(document.activeElement).toBe(button('Cancel'))
  // Between two stops the browser moves the focus itself.
  expect(tab()).toBe(true)
  expect(tab(true)).toBe(false)
  expect(document.activeElement).toBe(button('End session'))
  button('Behind').focus()
  expect(tab()).toBe(false)
  expect(document.activeElement).toBe(button('Cancel'))
})

it('the overlay on top has the keys, and the one under it has them back once it closes', () => {
  const both = (top: boolean) => (
    <>
      <Overlay onDismiss={vi.fn()}>
        <button>Save</button>
      </Overlay>
      {top && (
        <Overlay onDismiss={vi.fn()}>
          <button>Cancel</button>
        </Overlay>
      )}
    </>
  )
  const { rerender } = render(both(true))
  button('Cancel').focus()
  tab()
  expect(document.activeElement).toBe(button('Cancel'))
  rerender(both(false))
  tab()
  expect(document.activeElement).toBe(button('Save'))
})

it('leaves Tab to a menu a control in the overlay opened', () => {
  render(
    <>
      <div role="menu" tabIndex={-1}>
        Menu
      </div>
      <Overlay onDismiss={vi.fn()}>
        <button>Save</button>
      </Overlay>
    </>
  )
  screen.getByRole('menu').focus()
  expect(tab()).toBe(true)
})
