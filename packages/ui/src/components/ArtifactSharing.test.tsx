import { act, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { useRef, useState } from 'react'
import type { ArtifactLink } from '@floti/core/types'
import { expect, it, vi } from 'vitest'
import { overlayOpen } from '../lib/overlay'
import { ArtifactSharing, type ArtifactSharingProps } from './ArtifactSharing'

const link = (patch: Partial<ArtifactLink> = {}): ArtifactLink => ({
  phase: 'shared',
  address: 'https://computer.example.ts.net/k7mx/',
  problem: null,
  allowAt: null,
  settling: false,
  ...patch
})
/** The popup under a button that opens it, as its panel's header does. */
function Shared(props: ArtifactSharingProps) {
  const [at, setAt] = useState<DOMRect | null>(null)
  const anchorRef = useRef<HTMLButtonElement>(null)
  return (
    <>
      <button ref={anchorRef} aria-label="Share" onClick={(event) => setAt(event.currentTarget.getBoundingClientRect())} />
      {at !== null && <ArtifactSharing {...props} at={at} anchorRef={anchorRef} onDismiss={() => setAt(null)} />}
    </>
  )
}
const setup = async (patch: Partial<ArtifactSharingProps> = {}) => {
  const props = {
    title: 'Build times',
    on: true,
    problem: null,
    share: undefined,
    onShare: vi.fn(() => Promise.resolve<string | null>(null)),
    onOpen: vi.fn(),
    onCopy: vi.fn(() => Promise.resolve(true)),
    onSettings: vi.fn(),
    ...patch
  } satisfies ArtifactSharingProps
  const user = userEvent.setup()
  const view = render(<Shared {...props} />)
  await user.click(screen.getByRole('button', { name: 'Share' }))
  const links = (name: string) => within(screen.getByRole('region', { name }))
  return { props, user, view, links }
}

it('opens, copies and stops each link on its own', async () => {
  const tailnet = link({ address: 'https://computer.example.ts.net:7440/a1/' })
  const { props, user, links } = await setup({ share: { artifact: 'ab12', tailnet, public: link({ settling: true }) } })
  expect(screen.getByRole('dialog', { name: 'Share Build times' })).toBeTruthy()
  await user.click(links('Tailnet').getByRole('button', { name: 'Open link' }))
  expect(props.onOpen).toHaveBeenCalledWith(tailnet.address)
  await user.click(links('Public').getByRole('button', { name: 'Copy link' }))
  expect(props.onCopy).toHaveBeenCalledWith('https://computer.example.ts.net/k7mx/')
  expect(links('Public').getByRole('button', { name: 'Copied' })).toBeTruthy()
  expect(links('Tailnet').getByRole('button', { name: 'Copy link' })).toBeTruthy()
  expect(links('Public').getByText('Can take a minute to open the first time')).toBeTruthy()
  await user.click(links('Public').getByRole('button', { name: 'Stop sharing, Public' }))
  expect(props.onShare).toHaveBeenLastCalledWith(false, true)
  await user.click(links('Tailnet').getByRole('button', { name: 'Stop sharing, Tailnet' }))
  expect(props.onShare).toHaveBeenLastCalledWith(false, false)
})

it('is an overlay while it is open, so that no web page is drawn over it and the panels’ keys rest', async () => {
  const { user } = await setup()
  expect(overlayOpen()).toBe(true)
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Share' }))
  expect(overlayOpen()).toBe(false)
})

it('shares for one audience at a time and says why it was refused', async () => {
  let answer: (why: string | null) => void = () => undefined
  const onShare = vi.fn(() => new Promise<string | null>((resolve) => (answer = resolve)))
  const { user, links } = await setup({ onShare })
  expect(links('Tailnet').getByText('Not shared')).toBeTruthy()
  await user.click(links('Public').getByRole('button', { name: 'Share publicly' }))
  expect(onShare).toHaveBeenCalledExactlyOnceWith(true, true)
  expect(links('Public').getByText('Sharing…')).toBeTruthy()
  // Escape still closes it: the button that was pressed is off and cannot hold the keyboard.
  expect(document.activeElement).toBe(screen.getByRole('dialog'))
  expect(links('Tailnet').getByRole<HTMLButtonElement>('button', { name: 'Share on tailnet' }).disabled).toBe(true)
  await act(async () => answer('No port is free.'))
  expect(screen.getByRole('alert').textContent).toBe('No port is free.')
})

it('says what is in the way of a link: one that is down can be stopped, one that was not made can be asked for again', async () => {
  const { props, user, links } = await setup({
    share: {
      artifact: 'ab12',
      tailnet: link({ phase: 'failed', address: null, problem: 'Port 7440 is in use on this computer.' }),
      public: link({ phase: 'private', address: null, problem: 'Public links are off in your tailnet.', allowAt: 'https://login.example.com/f' })
    }
  })
  expect(links('Tailnet').getByText('Port 7440 is in use on this computer.')).toBeTruthy()
  expect(links('Tailnet').getByRole('button', { name: 'Stop sharing, Tailnet' })).toBeTruthy()
  await user.click(links('Public').getByRole('button', { name: 'Allow in Tailscale' }))
  expect(props.onOpen).toHaveBeenCalledWith('https://login.example.com/f')
  expect(links('Public').getByRole('button', { name: 'Share publicly' })).toBeTruthy()
})

it('says that a link was not copied', async () => {
  const { user, links } = await setup({ share: { artifact: 'ab12', tailnet: link(), public: null }, onCopy: vi.fn(async () => false) })
  await user.click(links('Tailnet').getByRole('button', { name: 'Copy link' }))
  expect(screen.getByRole('alert').textContent).toContain('Not copied')
})

it('leads to the setting while sharing is off, and shares nothing while its host cannot', async () => {
  const off = await setup({ on: false })
  expect(screen.queryByRole('region')).toBeNull()
  await off.user.click(screen.getByRole('button', { name: 'Open Settings' }))
  expect(off.props.onSettings).toHaveBeenCalledOnce()
  expect(screen.queryByRole('dialog')).toBeNull()
  off.view.unmount()
  // What is up again with it is seen, and can be stopped.
  const open = link({ phase: 'failed', address: null })
  const kept = await setup({ on: false, share: { artifact: 'ab12', tailnet: null, public: open } })
  expect(screen.getAllByRole('region')).toHaveLength(1)
  expect(kept.links('Public').getByText('Opens again once it is on')).toBeTruthy()
  await kept.user.click(kept.links('Public').getByRole('button', { name: 'Stop sharing, Public' }))
  expect(kept.props.onShare).toHaveBeenLastCalledWith(false, true)
  kept.view.unmount()
  const share = { artifact: 'ab12', tailnet: link({ phase: 'failed', address: null }), public: null }
  const { links } = await setup({ problem: 'Tailscale is not running.', share })
  expect(screen.getByText('Tailscale is not running.')).toBeTruthy()
  expect(links('Public').getByRole<HTMLButtonElement>('button', { name: 'Share publicly' }).disabled).toBe(true)
  expect(links('Tailnet').getByRole<HTMLButtonElement>('button', { name: 'Stop sharing, Tailnet' }).disabled).toBe(false)
})
