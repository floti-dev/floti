import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, it, vi } from 'vitest'
import { GroupBar, type GroupBarProps } from './GroupBar'

function bar(more: Partial<GroupBarProps> = {}): GroupBarProps {
  const props: GroupBarProps = {
    name: 'Morning',
    layout: [],
    sessions: 1,
    panels: 1,
    ended: [],
    onAdd: vi.fn(),
    onRename: vi.fn(),
    onResume: vi.fn(),
    onRemove: vi.fn(),
    ...more
  }
  render(<GroupBar {...props} />)
  return props
}

afterEach(() => {
  vi.useRealTimers()
})

it('has the keyboard in the name of a group just made, after a new panel’s terminal took it', async () => {
  // The test steps the frames: a real one can run before the terminal takes the keyboard.
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] })
  render(<textarea aria-label="Terminal" />)
  const props = bar({ name: 'Import, Labels', naming: true, onNamed: vi.fn() })
  screen.getByRole('textbox', { name: 'Terminal' }).focus()
  vi.advanceTimersToNextFrame()
  const field = screen.getByRole<HTMLInputElement>('textbox', { name: 'Rename this group' })
  expect(document.activeElement).toBe(field)
  expect(field.value.slice(field.selectionStart!, field.selectionEnd!)).toBe('Import, Labels')
  expect(props.onNamed).not.toHaveBeenCalled()
  await userEvent.keyboard('Morning{Enter}')
  expect(props.onRename).toHaveBeenCalledWith('Morning')
  expect(props.onNamed).toHaveBeenCalledExactlyOnceWith(true)
})

it('leaves the name Floti gave on Escape', async () => {
  const props = bar({ naming: true, onNamed: vi.fn() })
  await userEvent.keyboard('x{Escape}')
  expect(props.onRename).not.toHaveBeenCalled()
  expect(props.onNamed).toHaveBeenCalledOnce()
})

it('names a group anew and removes it from its menu', async () => {
  const { onRename, onRemove } = bar()
  expect(screen.getByText('1 session')).toBeDefined()
  await userEvent.dblClick(screen.getByRole('heading', { name: 'Morning' }))
  await userEvent.keyboard('Evening{Enter}')
  expect(onRename).toHaveBeenCalledWith('Evening')
  await userEvent.click(screen.getByRole('button', { name: 'Group menu' }))
  await userEvent.click(screen.getByRole('menuitem', { name: 'Remove group' }))
  expect(onRemove).toHaveBeenCalledOnce()
})

it('counts panels where it has no session', () => {
  bar({ sessions: 0, panels: 4 })
  expect(screen.getByText('4 panels')).toBeDefined()
})

it('offers its ended sessions to resume in its menu', async () => {
  const { onResume } = bar({ sessions: 0, panels: 0, ended: [{ panel: 7, name: 'Clip editor', backend: 'codex' }] })
  expect(screen.getByText('1 ended')).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: 'Group menu' }))
  await userEvent.click(screen.getByRole('menuitem', { name: 'Resume Clip editor' }))
  expect(onResume).toHaveBeenCalledWith(7)
})
