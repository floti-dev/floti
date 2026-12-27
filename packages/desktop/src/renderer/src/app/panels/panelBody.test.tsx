import { fireEvent, render, screen } from '@testing-library/react'
import { useEffect, useState, type JSX } from 'react'
import { beforeEach, expect, it, vi } from 'vitest'
import { createPanelBodies, PanelBody, PanelSlot } from './panelBody'

vi.mock('../bridge', () => import('../bridge.testkit'))

const made = vi.fn()

function Notes(): JSX.Element {
  const [draft, setDraft] = useState('')
  useEffect(() => made(), [])
  return (
    <input aria-label="Draft" value={draft} onChange={(event) => setDraft(event.target.value)} />
  )
}

function Area({ bodies, column = 1, onPress }: { bodies: ReturnType<typeof createPanelBodies>; column?: number; onPress?: () => void }): JSX.Element {
  return (
    <>
      <section key={column} aria-label="Notes" data-column={column}>
        <PanelSlot id="a" bodies={bodies} />
      </section>
      <PanelBody id="a" bodies={bodies} onPress={onPress}>
        <Notes />
      </PanelBody>
    </>
  )
}

let bodies: ReturnType<typeof createPanelBodies>

beforeEach(() => {
  made.mockClear()
  bodies = createPanelBodies()
})

it('keeps what a panel shows when its place in the window is drawn anew', () => {
  const { rerender } = render(<Area bodies={bodies} />)
  fireEvent.change(screen.getByLabelText('Draft'), { target: { value: 'half a thought' } })
  rerender(<Area bodies={bodies} column={2} />)
  expect(screen.getByLabelText<HTMLInputElement>('Draft').value).toBe('half a thought')
  expect(screen.getByLabelText('Draft').closest('[data-column="2"]')).not.toBeNull()
  expect(made).toHaveBeenCalledTimes(1)
})

it('says a press in a panel before what is in it hears of it', () => {
  const onPress = vi.fn()
  render(<Area bodies={bodies} onPress={onPress} />)
  fireEvent.pointerDown(screen.getByLabelText('Draft'))
  expect(onPress).toHaveBeenCalledTimes(1)
})
