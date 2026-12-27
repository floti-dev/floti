import { act, fireEvent, render, screen } from '@testing-library/react'
import type { RenderedMarkdown } from '@floti/core'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { overlayOpen } from '../lib/overlay'
import type { NoteStart } from './LinkCard'
import { MarkdownBody } from './MarkdownBody'
import { TOOLTIP_DELAY_MS } from './Tooltip'

const LINKS = {
  html:
    '<a href="#" title="/v/plan.md" data-wikilink-path="/v/plan.md">plan</a> <a href="#" data-wikilink-path="/v/a.ts">code</a> <a href="https://example.com">web</a>',
  headings: []
} as unknown as RenderedMarkdown

const read = vi.fn<(path: string) => Promise<NoteStart | null>>()
// jsdom does no layout: the note's scroll to its top is a no-op.
beforeAll(() => {
  Element.prototype.scrollTo ??= function scrollTo() {}
})
beforeEach(() => {
  vi.useFakeTimers()
  read.mockReset().mockResolvedValue({ title: 'The plan', html: '<h1>The plan</h1><p>First <strong>lines</strong>.</p>' })
  render(<MarkdownBody path="/v/index.md" rendered={LINKS} onOpenPath={vi.fn()} onReadStart={read} onOpenExternal={vi.fn()} />)
})
afterEach(() => vi.useRealTimers())

const wait = (ms: number): Promise<void> =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
const link = (name: string): HTMLElement => screen.getByRole('link', { name })
const card = (): HTMLElement | null => document.querySelector('[data-link-card]')

it('shows a note’s title and first lines once the pointer has rested, over a page as a menu is', async () => {
  fireEvent.pointerOver(link('plan'))
  await wait(TOOLTIP_DELAY_MS - 1)
  expect(read).not.toHaveBeenCalled()
  expect(card()).toBeNull()

  await wait(1)
  expect(read.mock.calls).toEqual([['/v/plan.md']])
  // The heading that is the title is not said twice.
  expect(card()?.textContent).toBe('The planFirst lines.')
  expect(card()?.querySelector('strong')?.textContent).toBe('lines')
  expect(overlayOpen()).toBe(true)
  // The platform's own hint does not stand over it.
  expect(link('plan').title).toBe('')
})

it('goes when the pointer has left both the link and the card, and with Escape', async () => {
  fireEvent.pointerOver(link('plan'))
  await wait(TOOLTIP_DELAY_MS)
  fireEvent.pointerOut(link('plan'), { relatedTarget: document.body })
  fireEvent.pointerEnter(card()!)
  await wait(5_000)
  expect(card()).not.toBeNull()
  fireEvent.pointerLeave(card()!)
  await wait(5_000)
  expect(card()).toBeNull()
  expect(overlayOpen()).toBe(false)

  fireEvent.pointerOver(link('plan'))
  await wait(TOOLTIP_DELAY_MS)
  expect(card()).not.toBeNull()
  fireEvent.keyDown(window, { key: 'Escape' })
  expect(card()).toBeNull()
})

it('reads nothing for a link the pointer only crossed, and shows no answer that comes after it left', async () => {
  fireEvent.pointerOver(link('plan'))
  await wait(TOOLTIP_DELAY_MS / 2)
  fireEvent.pointerOut(link('plan'), { relatedTarget: document.body })
  await wait(5_000)
  expect(read).not.toHaveBeenCalled()

  let answer = (_: NoteStart): void => undefined
  read.mockReturnValue(new Promise((resolve) => (answer = resolve)))
  fireEvent.pointerOver(link('plan'))
  await wait(TOOLTIP_DELAY_MS)
  fireEvent.pointerOut(link('plan'), { relatedTarget: document.body })
  answer({ title: 'Late', html: '' })
  await wait(0)
  expect(card()).toBeNull()
})

it('shows the path of a file that is no note without reading it, and nothing for the web', async () => {
  fireEvent.pointerOver(link('web'))
  await wait(TOOLTIP_DELAY_MS)
  expect(card()).toBeNull()
  fireEvent.pointerOver(link('code'))
  await wait(TOOLTIP_DELAY_MS)
  expect(card()?.textContent).toBe('/v/a.ts')
  expect(read).not.toHaveBeenCalled()
})
