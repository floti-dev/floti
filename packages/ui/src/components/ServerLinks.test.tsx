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
  expect(on.onShare).toHaveBeenCalledWith(shared, false, false)
})

it('shares another server when asked, and says why one has no link', async () => {
  const on = show([server(8080, 'private'), server(8081, 'refused'), server(8082, 'starting')])
  await userEvent.click(screen.getByRole('button', { name: 'Share port 8080' }))
  expect(on.onShare).toHaveBeenCalledWith(server(8080, 'private'), true, false)
  expect(screen.getByText(/refuses the link/)).toBeTruthy()
  expect(screen.getByText('Sharing…', { exact: false }).textContent).toBe('Port 8082 Sharing…')
  expect(screen.queryByRole('button', { name: 'Share port 8082' })).toBeNull()
})

it('marks a public link as public, beside the one on the tailnet, to open, copy and stop by itself', async () => {
  const PUBLIC = 'https://computer.example.ts.net'
  const link = { phase: 'shared', address: PUBLIC, problem: null, allowAt: null, settling: true } as const
  const open = { ...shared, public: link }
  const on = show([open])
  expect(screen.getByText('Public')).toBeTruthy()
  expect(screen.getByText('Can take a minute to open the first time')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: PUBLIC }))
  expect(on.onOpen).toHaveBeenCalledWith(PUBLIC)
  await userEvent.click(screen.getByRole('button', { name: 'Stop sharing port 5173 publicly' }))
  expect(on.onShare).toHaveBeenCalledWith(open, false, true)
  expect(screen.queryByRole('button', { name: 'Share port 5173 publicly' })).toBeNull()
})

it('shares a server publicly where its host can, and says why it did not with the page that allows it', async () => {
  const off = {
    phase: 'failed',
    address: null,
    problem: 'Public links are off in your tailnet.',
    allowAt: 'https://login.tailscale.com/f/funnel',
    settling: false
  } as const
  const plain = { ...shared, public: null }
  // The last is on a host that makes no public links.
  const on = show([plain, { ...server(8080, 'private'), public: off }, server(8081, 'private')])
  await userEvent.click(screen.getByRole('button', { name: 'Share port 5173 publicly' }))
  expect(on.onShare).toHaveBeenCalledWith(plain, true, true)
  expect(screen.getByText('Public links are off in your tailnet.')).toBeTruthy()
  await userEvent.click(screen.getByRole('button', { name: 'Allow in Tailscale' }))
  expect(on.onOpen).toHaveBeenCalledWith(off.allowAt)
  expect(screen.getByRole('button', { name: 'Share port 8080 publicly' })).toBeTruthy()
  expect(screen.queryByRole('button', { name: 'Share port 8081 publicly' })).toBeNull()
})

it('does not call a server with only a public link not shared', () => {
  const link = { phase: 'shared', address: 'https://a', problem: null, allowAt: null, settling: false } as const
  show([{ ...server(8080, 'private'), public: link }])
  expect(screen.getByText('Public only')).toBeTruthy()
  expect(screen.queryByText('Not shared')).toBeNull()
})

it('is nothing without a server', () => {
  show([])
  expect(screen.queryByRole('list')).toBeNull()
})
