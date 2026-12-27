import { fireEvent, render, screen } from '@testing-library/react'
import { useState, type JSX } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { arrangementOf, focusedPanel, focusPanel, openPanel, paneId, panelsOf, sessionRef } from '@floti/core/types'
import { bridge } from '../bridge.testkit'
import { useKeyboardToPanel } from './panelKeyboard'
import { usePanelKeys } from './usePanelKeys'

vi.mock('../bridge', () => import('../bridge.testkit'))

const two = focusPanel(openPanel(arrangementOf(sessionRef(1)), sessionRef(2), { maker: sessionRef(1) }), 'session:1')

function Panels(): JSX.Element {
  const [now, commit] = useState(two)
  const keyboardToPanel = useKeyboardToPanel(() => false)
  usePanelKeys({ onShow: now, covered: false, commit, close: () => undefined, float: () => undefined, keyboardToPanel, onSplit: () => undefined, gap: 0 })
  const inFocus = paneId(focusedPanel(now)!)
  return (
    <>
      <button
        onClick={() => {
          commit((current) => focusPanel(current, 'session:2'))
          keyboardToPanel()
        }}
      >
        Show
      </button>
      {panelsOf(now).map(paneId).map((id) => (
        <section key={id} data-panel={id} data-panel-focused={id === inFocus ? '' : undefined} tabIndex={-1}>
          <div className="pane-body">
            <div className="xterm">
              <textarea />
            </div>
          </div>
        </section>
      ))}
    </>
  )
}

const marked = (): string | null | undefined => document.querySelector('[data-panel-focused]')?.getAttribute('data-panel')
const typedIn = (): string | null | undefined => document.activeElement?.closest('[data-panel]')?.getAttribute('data-panel')

beforeEach(() => {
  bridge.reset()
  // A frame that comes before React draws.
  vi.stubGlobal('requestAnimationFrame', (run: () => void) => run())
  render(<Panels />)
})

it('has the keyboard in the panel that is marked as soon as a key says so', () => {
  // As main's word comes: outside anything React batches by itself.
  for (const edge of ['right', 'left', 'right', 'left'] as const) {
    bridge.emit('panelKeys:state', { on: false, command: { do: 'go', edge } })
    expect(marked()).toBe(edge === 'right' ? 'session:2' : 'session:1')
    expect(typedIn()).toBe(marked())
  }
})

it('gives the keyboard only once the change it was asked for with is drawn', () => {
  fireEvent.click(screen.getByRole('button', { name: 'Show' }))
  expect(marked()).toBe('session:2')
  expect(typedIn()).toBe('session:2')
})
