import { useState } from 'react'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { GroupBar, KeepGroupBar } from './GroupBar'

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

it('keeps the name when the group was not made, and leaves on Escape', async () => {
  render(<Keep onKeep={() => Promise.resolve(false)} />)
  await userEvent.click(screen.getByRole('button', { name: 'Keep as group' }))
  await userEvent.keyboard('Morning{Enter}')
  expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Group name' }).value).toBe('Morning')
  await userEvent.keyboard('{Escape}')
  expect(screen.queryByRole('textbox')).toBeNull()
})

it('names a group anew and removes it from its menu', async () => {
  const [onRename, onRemove] = [vi.fn(), vi.fn()]
  render(<GroupBar name="Morning" sessions={1} beside={{ entries: [], onOpen: vi.fn() }} onRename={onRename} onRemove={onRemove} />)
  expect(screen.getByText('1 session')).toBeDefined()
  await userEvent.dblClick(screen.getByRole('heading', { name: 'Morning' }))
  await userEvent.keyboard('Evening{Enter}')
  expect(onRename).toHaveBeenCalledWith('Evening')
  await userEvent.click(screen.getByRole('button', { name: 'Group menu' }))
  await userEvent.click(screen.getByRole('menuitem', { name: 'Remove group' }))
  expect(onRemove).toHaveBeenCalledOnce()
})

it('says which of the panels set aside is a public artifact', async () => {
  const artifact = (panel: string, name: string, isPublic: boolean) => ({ panel, name, icon: { kind: 'artifact' } as const, what: 'Artifact', isPublic })
  const aside = { entries: [artifact('artifact:a', 'Costs', true), artifact('artifact:b', 'Times', false)], onOpen: vi.fn() }
  render(<GroupBar name="Release" sessions={1} aside={aside} beside={{ entries: [], onOpen: vi.fn() }} onRemove={vi.fn()} />)
  await userEvent.click(screen.getByRole('button', { name: '2 more' }))
  expect(screen.getAllByRole('menuitem').map((row) => row.textContent)).toEqual(['CostsPublic', 'Times'])
})

it('leads to the panels set aside, and has no Rename where the name is not the person’s', async () => {
  const onOpen = vi.fn()
  const aside = { entries: [{ panel: 'file:a', name: 'a.md', icon: { kind: 'file' } as const, what: 'app' }], onOpen }
  render(<GroupBar name="Open before" sessions={0} panels={4} aside={aside} beside={{ entries: [], onOpen: vi.fn() }} onRemove={vi.fn()} />)
  expect(screen.getByText('4 panels')).toBeDefined()
  await userEvent.click(screen.getByRole('button', { name: '1 more' }))
  await userEvent.click(screen.getByRole('menuitem', { name: 'a.md' }))
  expect(onOpen).toHaveBeenCalledWith('file:a')
  await userEvent.click(screen.getByRole('button', { name: 'Group menu' }))
  expect(screen.queryByRole('menuitem', { name: 'Rename' })).toBeNull()
})
