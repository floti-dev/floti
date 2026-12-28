import { cleanup, fireEvent, render, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { act } from 'react'
import type { OwnWindow } from '@floti/ui'
import type { TextMenuAsk } from '../../../shared/textMenu'
import { bridge } from './bridge.testkit'
import { addPanelWindow } from './panels/flotiWindows'
import { TextMenu } from './TextMenu'

vi.mock('./bridge', () => import('./bridge.testkit'))

const MISSPELLED: TextMenuAsk = { misspelled: 'mesage', suggestions: ['message', 'massage'], commands: ['paste', 'selectAll'] }

beforeEach(() => bridge.reset())
afterEach(cleanup)

const rows = (body: HTMLElement = document.body): (string | null)[] => within(body).queryAllByRole('menuitem').map((each) => each.textContent)
const rightClick = (on: Element, ask: TextMenuAsk): void => {
  fireEvent.contextMenu(on)
  act(() => bridge.emit('textMenu:asked', ask))
}

/** A field that ends when the keyboard leaves it, as a name being changed does. */
function world() {
  const left = vi.fn()
  const typed = vi.fn()
  const view = render(
    <>
      <textarea onBlur={left} onKeyDown={typed} />
      <div className="xterm">
        <textarea aria-label="terminal" />
      </div>
      <TextMenu />
    </>
  )
  const field = view.container.querySelector('textarea') as HTMLTextAreaElement
  field.focus()
  return { field, left, typed, terminal: view.getByLabelText('terminal') }
}

it('lists the suggestions first, and puts the chosen one in place with the keyboard still in the field', () => {
  const { field, left } = world()
  rightClick(field, MISSPELLED)
  expect(rows()).toEqual(['message', 'massage', 'Add to dictionary', 'Paste', 'Select all'])
  fireEvent.click(within(document.body).getByText('massage'))
  expect(bridge.sent('textMenu:act')).toEqual([{ act: { do: 'replace', word: 'massage' } }])
  expect(rows()).toEqual([])
  expect(left).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(field)
})

it('is worked with the keys, none of which reach the field', () => {
  const { field, typed } = world()
  rightClick(field, MISSPELLED)
  for (const key of ['ArrowDown', 'ArrowDown', 'Enter']) fireEvent.keyDown(field, { key })
  expect(bridge.sent('textMenu:act')).toEqual([{ act: { do: 'learn', word: 'mesage' } }])
  rightClick(field, MISSPELLED)
  fireEvent.keyDown(field, { key: 'Escape' })
  expect(rows()).toEqual([])
  expect(typed).not.toHaveBeenCalled()
  fireEvent.keyDown(field, { key: 'a' })
  expect(typed).toHaveBeenCalledOnce()
})

it('leaves a terminal’s right click as it is', () => {
  const { terminal } = world()
  rightClick(terminal, { misspelled: null, suggestions: [], commands: ['paste'] })
  expect(rows()).toEqual([])
})

it('opens in the panel’s window the click was in, and acts there', () => {
  world()
  const view = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
  // The setup gives jsdom's own window one, which a frame's is not.
  view.Element.prototype.scrollIntoView = vi.fn()
  let gone = (): void => undefined
  act(() => void (gone = addPanelWindow(view, 'panel')))
  const field = view.document.body.appendChild(view.document.createElement('textarea'))
  rightClick(field, { ...MISSPELLED, window: 'panel' })
  expect(rows()).toEqual([])
  fireEvent.click(within(view.document.body).getByText('Paste'))
  expect(bridge.sent('textMenu:act')).toEqual([{ window: 'panel', act: { do: 'paste' } }])
  gone()
})
