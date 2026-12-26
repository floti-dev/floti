import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useState, type JSX } from 'react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { Button } from './Button'
import { Field, Search, TextInput } from './Field'
import { IconButton } from './IconButton'
import { ListRow } from './ListRow'
import { NoticeBar } from './NoticeBar'
import { SectionLabel } from './SectionLabel'
import { Segmented } from './Segmented'
import { HostMark, StateMark } from './StateMark'
import { Switch } from './Switch'
import { Tooltip, TOOLTIP_DELAY_MS } from './Tooltip'

/** The shared controls (DESIGN.md 4): what each one is to a keyboard and a screen reader, and what it calls. */

describe('Button and IconButton', () => {
  it('submit nothing unless told to, and pass on what they are given', async () => {
    const press = vi.fn()
    render(
      <form onSubmit={(event) => event.preventDefault()}>
        <Button data-go onClick={press}>
          Go
        </Button>
        <IconButton label="Close" onClick={press}>
          ×
        </IconButton>
      </form>
    )
    const go = screen.getByRole('button', { name: 'Go' })
    expect(go.getAttribute('type')).toBe('button')
    expect(go.hasAttribute('data-go')).toBe(true)
    const close = screen.getByRole('button', { name: 'Close' })
    expect(close.title).toBe('Close')
    const user = userEvent.setup()
    await user.click(go)
    await user.click(close)
    expect(press).toHaveBeenCalledTimes(2)
  })
})

describe('Segmented', () => {
  const options = [
    { id: 'a', name: 'One' },
    { id: 'b', name: 'Two', disabled: true },
    { id: 'c', name: 'Three' }
  ] as const
  function Held({ onChoose }: { onChoose: (id: string) => void }): JSX.Element {
    const [chosen, setChosen] = useState<'a' | 'b' | 'c' | null>('a')
    return (
      <Segmented
        label="Which"
        options={options}
        chosen={chosen}
        mark="data-which"
        onChoose={(id) => {
          onChoose(id)
          setChosen(id)
        }}
      />
    )
  }

  it('is one stop for Tab, and the arrows choose, past what is off and round the end', async () => {
    const onChoose = vi.fn()
    render(<Held onChoose={onChoose} />)
    const user = userEvent.setup()
    await user.tab()
    expect(document.activeElement).toBe(screen.getByRole('radio', { name: 'One' }))
    await user.keyboard('{ArrowRight}')
    expect(onChoose).toHaveBeenLastCalledWith('c')
    expect(document.activeElement).toBe(screen.getByRole('radio', { name: 'Three', checked: true }))
    await user.keyboard('{ArrowRight}')
    expect(onChoose).toHaveBeenLastCalledWith('a')
    await user.tab()
    expect(document.activeElement).toBe(document.body)
  })

  it('does not choose again what is chosen', async () => {
    const onChoose = vi.fn()
    render(<Held onChoose={onChoose} />)
    await userEvent.setup().click(screen.getByRole('radio', { name: 'One' }))
    expect(onChoose).not.toHaveBeenCalled()
    expect(document.querySelector('[data-which="c"]')).not.toBeNull()
  })
})

describe('Switch', () => {
  it('says whether it is on and asks for the other', async () => {
    const onChange = vi.fn()
    render(<Switch label="Sound" on onChange={onChange} />)
    await userEvent.setup().click(screen.getByRole('switch', { name: 'Sound', checked: true }))
    expect(onChange).toHaveBeenCalledWith(false)
  })
})

describe('Field and Search', () => {
  it('ties a control to its label, and to its error in place of its hint', () => {
    const field = (error: string | null): JSX.Element => (
      <Field label="Name" hint="Any word." error={error}>
        {(control) => <TextInput {...control} />}
      </Field>
    )
    const { rerender } = render(field(null))
    const input = screen.getByLabelText('Name')
    const said = (): string | null | undefined => document.getElementById(input.getAttribute('aria-describedby') ?? '')?.textContent
    expect(said()).toBe('Any word.')
    expect(input.hasAttribute('aria-invalid')).toBe(false)
    rerender(field('That name is taken.'))
    expect(said()).toBe('That name is taken.')
    expect(input.getAttribute('aria-invalid')).toBe('true')
    expect(screen.getByRole('alert').textContent).toBe('That name is taken.')
  })

  it('offers to empty a search only once there is something in it', async () => {
    const onChange = vi.fn()
    const { rerender } = render(<Search label="Search files" value="" onChange={onChange} clearLabel="Clear" />)
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull()
    rerender(<Search label="Search files" value="ab" onChange={onChange} clearLabel="Clear" />)
    await userEvent.setup().click(screen.getByRole('button', { name: 'Clear' }))
    expect(onChange).toHaveBeenCalledWith('')
  })
})

describe('ListRow', () => {
  it('says which row is chosen', () => {
    render(
      <>
        <ListRow title="First" detail="main" />
        <ListRow title="Second" chosen />
      </>
    )
    expect(screen.getByRole('button', { name: /First/ }).hasAttribute('aria-current')).toBe(false)
    expect(screen.getByRole('button', { name: 'Second' }).getAttribute('aria-current')).toBe('true')
  })

  it('has its actions beside its own button, where the keyboard reaches them without opening the row', async () => {
    const open = vi.fn()
    const end = vi.fn()
    render(<ListRow title="First" onClick={open} actions={<IconButton label="End" size="row" onClick={end} />} />)
    const user = userEvent.setup()
    await user.tab()
    await user.tab()
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'End' }))
    await user.keyboard('{Enter}')
    expect(end).toHaveBeenCalledTimes(1)
    expect(open).not.toHaveBeenCalled()
  })
})

describe('SectionLabel and NoticeBar', () => {
  it('folds what is under the label, and says whether it is folded', async () => {
    const onToggle = vi.fn()
    render(
      <SectionLabel count={3} fold={{ folded: true, onToggle }}>
        Elsewhere
      </SectionLabel>
    )
    await userEvent.setup().click(screen.getByRole('button', { name: /Elsewhere/, expanded: false }))
    expect(onToggle).toHaveBeenCalledTimes(1)
  })

  it('offers to close a notice only where it can be closed', async () => {
    const onClose = vi.fn()
    const { rerender } = render(<NoticeBar>Update ready</NoticeBar>)
    expect(screen.queryByRole('button')).toBeNull()
    rerender(<NoticeBar onClose={onClose}>Update ready</NoticeBar>)
    await userEvent.setup().click(screen.getByRole('button', { name: 'Close' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })
})

describe('the state marks', () => {
  it('tell running, at rest, waiting, finished, gone wrong and not known apart by shape, not only by colour', () => {
    const { container } = render(
      <>
        {(['busy', 'idle', 'waiting', 'ended', 'error', null] as const).map((state) => (
          <StateMark key={state ?? 'unknown'} state={state} />
        ))}
      </>
    )
    const shapes = [...container.querySelectorAll('svg')].map((svg) => svg.innerHTML)
    expect(new Set(shapes).size).toBe(6)
  })

  it('say whether a host is connected', () => {
    const { container } = render(<HostMark connected />)
    expect(container.querySelector('[data-host-mark="connected"]')).not.toBeNull()
  })
})

describe('Tooltip', () => {
  afterEach(() => vi.useRealTimers())

  it('comes once the pointer has rested, and goes with it', () => {
    vi.useFakeTimers()
    render(
      <Tooltip says="Opens a session">
        <button type="button">New</button>
      </Tooltip>
    )
    const control = screen.getByRole('button', { name: 'New' })
    fireEvent.pointerOver(control)
    expect(screen.queryByRole('tooltip')).toBeNull()
    act(() => vi.advanceTimersByTime(TOOLTIP_DELAY_MS))
    const tip = screen.getByRole('tooltip')
    expect(tip.textContent).toBe('Opens a session')
    expect(control.getAttribute('aria-describedby')).toBe(tip.id)
    fireEvent.pointerOut(control)
    expect(screen.queryByRole('tooltip')).toBeNull()
    expect(control.hasAttribute('aria-describedby')).toBe(false)
  })
})
