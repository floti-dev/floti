import { useState } from 'react'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, it, vi } from 'vitest'
import { GroupBar, KeepGroupBar, type GroupBarProps } from './GroupBar'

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

function Keep({ onKeep }: { onKeep: (name: string) => Promise<boolean> }) {
  const [naming, setNaming] = useState(false)
  return <KeepGroupBar sessions={2} naming={naming} onNaming={setNaming} onKeep={onKeep} />
}

it('asks for a name, and makes the group with it', async () => {
  const onKeep = vi.fn(() => Promise.resolve(true))
  render(<Keep onKeep={onKeep} />)
  await userEvent.click(screen.getByRole('button', { name: 'Keep as group' }))
  expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Keep as group' }).disabled).toBe(true)
  await userEvent.keyboard('  Morning {Enter}')
  expect(onKeep).toHaveBeenCalledWith('Morning')
  expect(screen.queryByRole('textbox')).toBeNull()
})

afterEach(() => {
  vi.useRealTimers()
})

it('has the keyboard in the name after a new panel’s terminal took it', async () => {
  // The test steps the frames: a real one can run before the terminal takes the keyboard.
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] })
  render(
    <>
      <Keep onKeep={() => Promise.resolve(true)} />
      <textarea aria-label="Terminal" />
    </>
  )
  await userEvent.click(screen.getByRole('button', { name: 'Keep as group' }))
  screen.getByRole('textbox', { name: 'Terminal' }).focus()
  vi.advanceTimersToNextFrame()
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Group name' }))
})

it('keeps the name when the group was not made, and leaves on Escape', async () => {
  render(<Keep onKeep={() => Promise.resolve(false)} />)
  await userEvent.click(screen.getByRole('button', { name: 'Keep as group' }))
  await userEvent.keyboard('Morning{Enter}')
  expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Group name' }).value).toBe('Morning')
  await userEvent.keyboard('{Escape}')
  expect(screen.queryByRole('textbox')).toBeNull()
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
