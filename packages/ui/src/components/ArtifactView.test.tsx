import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import type { ArtifactVersion } from '@floti/core/types'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { disposeArtifactFrames } from '../lib/artifactFrames'
import { ArtifactView, type ArtifactViewProps } from './ArtifactView'

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn()
  // Chromium's state-preserving move, which jsdom does not have.
  Object.defineProperty(Element.prototype, 'moveBefore', {
    value(this: Element, node: Node, child: Node | null) {
      this.insertBefore(node, child)
    },
    configurable: true
  })
})
afterEach(() => {
  cleanup()
  disposeArtifactFrames(() => true)
  delete (Element.prototype as { moveBefore?: unknown }).moveBefore
})

const version = (number: number): ArtifactVersion => ({
  number,
  kind: 'html',
  session: 7,
  sessionTitle: 'CI cache',
  backend: 'codex',
  madeAt: `2026-12-0${String(number)}T10:00:00Z`,
  picture: false
})
const setup = (patch: Partial<ArtifactViewProps> = {}) => {
  const props = {
    title: 'Build times',
    version: 3,
    versions: [version(3), version(2), version(1)],
    page: { phase: 'ready', url: 'floti-page://ab12/3/index.html' },
    frame: 'artifact:ab12',
    compact: false,
    onVersion: vi.fn(),
    onRetry: vi.fn(),
    onLoaded: vi.fn(),
    asksWhom: 'To CI cache',
    onAsk: vi.fn(() => Promise.resolve<string | null>(null)),
    onDelete: vi.fn(() => Promise.resolve<string | null>(null)),
    ...patch
  } satisfies ArtifactViewProps
  const view = render(<ArtifactView {...props} />)
  return { props, view, user: userEvent.setup() }
}

it('shows the page in a frame that may run scripts and nothing more', () => {
  const { props } = setup()
  const frame = screen.getByTitle('Build times')
  expect(frame.getAttribute('sandbox')).toBe('allow-scripts')
  expect(frame.getAttribute('src')).toBe('floti-page://ab12/3/index.html')
  fireEvent.load(frame)
  expect(props.onLoaded).toHaveBeenCalledWith(frame)
})

it('stands the page on white, and leaves a dark one its own ground', () => {
  setup()
  expect([...screen.getByTitle('Build times').classList]).toEqual(expect.arrayContaining(['bg-white', 'scheme-normal']))
})

it('moves its frame with the state-preserving move, and makes another only for another page', () => {
  const move = vi.spyOn(Element.prototype as unknown as { moveBefore: () => void }, 'moveBefore')
  const { props, view } = setup()
  const frame = screen.getByTitle('Build times')
  fireEvent.load(frame)
  view.unmount()
  render(<ArtifactView {...props} title="Build times by day" />)
  expect(screen.getByTitle('Build times by day')).toBe(frame)
  expect(move).toHaveBeenCalledTimes(2)
  // Told of the page it has, which will not load again.
  expect(props.onLoaded).toHaveBeenCalledTimes(2)
  cleanup()
  render(<ArtifactView {...props} page={{ phase: 'ready', url: 'floti-page://ab12/2/index.html' }} />)
  expect(document.querySelectorAll('iframe')).toHaveLength(1)
  expect(screen.getByTitle('Build times').getAttribute('src')).toBe('floti-page://ab12/2/index.html')
})

it('lists the versions beside the page, and in a menu where there is little room', async () => {
  const { props, user } = setup()
  await user.click(screen.getByRole('button', { name: 'Version 3', pressed: false }))
  const list = screen.getByRole('complementary', { name: 'Versions' })
  expect(within(list).getAllByRole('button', { name: /^Version/ })).toHaveLength(3)
  expect(within(list).getByRole('button', { current: true }).textContent).toContain('Version 3')
  await user.click(within(list).getByRole('button', { name: /^Version 2/ }))
  expect(props.onVersion).toHaveBeenCalledExactlyOnceWith(2)
  await user.click(within(list).getByRole('button', { name: 'Close versions' }))
  expect(screen.queryByRole('complementary')).toBeNull()
})

it('has its versions in a menu where it is narrow', async () => {
  const { props, user } = setup({ compact: true, version: 1 })
  await user.click(screen.getByRole('button', { name: 'Version 1' }))
  await user.click(screen.getByRole('menuitemcheckbox', { name: /Version 3/ }))
  expect(props.onVersion).toHaveBeenCalledExactlyOnceWith(3)
})

it('sends what to change, and keeps the words when they were not taken', async () => {
  const onAsk = vi.fn(() => Promise.resolve<string | null>('That session ended.'))
  const { user } = setup({ onAsk })
  const button = screen.getByRole('button', { name: 'Ask for changes' })
  await user.click(button)
  const box = screen.getByRole('dialog', { name: 'Ask for changes' })
  expect(box.textContent).toContain('To CI cache')
  expect(within(box).getByRole('button', { name: 'Send' })).toHaveProperty('disabled', true)
  await user.type(within(box).getByRole('textbox'), 'Sort by day{Enter}')
  expect(onAsk).toHaveBeenCalledWith('Sort by day', expect.any(Function))
  expect((await within(box).findByRole('alert')).textContent).toContain('That session ended.')
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()

  await user.click(button)
  expect(screen.getByRole('textbox')).toHaveProperty('value', 'Sort by day')
  onAsk.mockResolvedValue(null)
  await user.click(screen.getByRole('button', { name: 'Send' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.getByRole('button', { name: 'Sent' })).toBeTruthy()
})

it('deletes only once asked, and says why when it could not', async () => {
  const onDelete = vi.fn(() => Promise.resolve<string | null>('build-box is not connected.'))
  const { user } = setup({ onDelete })
  await user.click(screen.getByRole('button', { name: 'More' }))
  await user.click(screen.getByRole('menuitem', { name: 'Delete artifact' }))
  expect(onDelete).not.toHaveBeenCalled()
  await user.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: /^Delete/ }))
  expect(await screen.findByText('build-box is not connected.')).toBeTruthy()
})

it('offers the page again after it tried to open an address outside, which leaves its frame empty', async () => {
  const { props, user } = setup()
  fireEvent(document, Object.assign(new Event('securitypolicyviolation'), { effectiveDirective: 'img-src' }))
  fireEvent.load(screen.getByTitle('Build times'))
  expect(props.onLoaded).toHaveBeenCalledOnce()
  fireEvent(document, Object.assign(new Event('securitypolicyviolation'), { effectiveDirective: 'frame-src' }))
  fireEvent.load(screen.getByTitle('Build times'))
  expect(props.onLoaded).toHaveBeenCalledOnce()
  expect(screen.queryByTitle('Build times')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Show page' }))
  expect(screen.getByTitle('Build times')).toBeTruthy()
})

it('says why a version could not be opened, and tries again', async () => {
  const { props, user } = setup({ page: { phase: 'failed', problem: 'build-box is not connected.' } })
  expect(screen.getByText('build-box is not connected.')).toBeTruthy()
  expect(document.querySelector('iframe')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Try again' }))
  expect(props.onRetry).toHaveBeenCalled()
})

it('says in its bar that it is public, at any width', () => {
  for (const compact of [false, true]) {
    const { view } = setup({ compact, isPublic: true })
    expect(view.container.querySelector('header')?.textContent).toContain('Public')
    view.unmount()
  }
  setup()
  expect(screen.queryByText('Public')).toBeNull()
})
