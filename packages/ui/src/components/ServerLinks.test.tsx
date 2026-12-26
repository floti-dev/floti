import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { ServerShare } from '@floti/core/types'
import { expect, it, vi } from 'vitest'
import { ServerLinks } from './ServerLinks'

const ADDRESS = 'https://computer.example.ts.net:5173'
const shared: ServerShare = { session: 3, port: 5173, phase: 'shared', address: ADDRESS }
const server = (port: number, phase: ServerShare['phase']): ServerShare => ({ session: 3, port, phase, address: null })

function show(servers: readonly ServerShare[]) {
  const on = { onOpen: vi.fn(), onCopy: vi.fn(async () => true), onShare: vi.fn() }
  render(<ServerLinks servers={servers} {...on} />)
  return on
}

it('opens, copies and stops a link', async () => {
  const on = show([shared])
  await userEvent.click(screen.getByRole('button', { name: ADDRESS }))
  expect(on.onOpen).toHaveBeenCalledWith(ADDRESS)
  await userEvent.click(screen.getByRole('button', { name: 'Copy link' }))
  expect(on.onCopy).toHaveBeenCalledWith(ADDRESS)
  expect(await screen.findByRole('button', { name: 'Copied' })).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'Stop sharing port 5173' }))
  expect(on.onShare).toHaveBeenCalledWith(shared, false)
})

it('shares another server when asked, and says why one has no link', async () => {
  const on = show([server(8080, 'private'), server(8081, 'refused'), server(8082, 'starting')])
  await userEvent.click(screen.getByRole('button', { name: 'Share port 8080' }))
  expect(on.onShare).toHaveBeenCalledWith(server(8080, 'private'), true)
  expect(screen.getByText(/refuses the link/)).toBeTruthy()
  expect(screen.getByText('Sharing…', { exact: false }).textContent).toBe('Port 8082 Sharing…')
  expect(screen.queryByRole('button', { name: 'Share port 8082' })).toBeNull()
})

it('is nothing without a server', () => {
  show([])
  expect(screen.queryByRole('list')).toBeNull()
})
