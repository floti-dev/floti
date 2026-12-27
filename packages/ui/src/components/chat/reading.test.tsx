import { act, fireEvent, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Row } from '@floti/core/chat'
import { Chat } from './Chat'
import { actions, answered, chatProps, EMPTY, said, talk } from './chat.testkit'

/**
 * jsdom lays nothing out, so this does: each row is as high as `heights` says,
 * the list is `VIEW` high, and the observers are told by hand.
 */
const VIEW = 300
const heights = new Map<string, number>()
let offset = 0
let resized: (() => void)[] = []
let seen: { tell: IntersectionObserverCallback; watched: Set<Element> }[] = []

const rowsIn = (list: Element) => [...list.querySelectorAll<HTMLElement>('[data-row]')]
const heightOf = (row: HTMLElement) => heights.get(row.dataset.row ?? '') ?? 100
const whole = (list: Element) => rowsIn(list).reduce((sum, row) => sum + heightOf(row), 0)
const isList = (element: Element) => element.getAttribute('aria-label') === 'Conversation'

function topOf(row: HTMLElement): number {
  const list = row.closest('[aria-label="Conversation"]')
  if (list === null) return 0
  let top = -offset
  for (const each of rowsIn(list)) {
    if (each === row) break
    top += heightOf(each)
  }
  return top
}

beforeEach(() => {
  heights.clear()
  offset = 0
  resized = []
  seen = []
  const define = (name: string, get: (this: HTMLElement) => number, set?: (this: HTMLElement, value: number) => void) =>
    Object.defineProperty(HTMLElement.prototype, name, { configurable: true, get, set: set ?? (() => {}) })
  define('clientHeight', function () {
    return isList(this) ? VIEW : 0
  })
  define('scrollHeight', function () {
    return isList(this) ? Math.max(VIEW, whole(this)) : 0
  })
  define('offsetHeight', function () {
    return this.dataset.row === undefined ? 0 : heightOf(this)
  })
  define(
    'scrollTop',
    function () {
      return isList(this) ? offset : 0
    },
    function (value) {
      if (isList(this)) offset = Math.min(Math.max(0, value), Math.max(0, whole(this) - VIEW))
    }
  )
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return this.dataset.row === undefined ? new DOMRect(0, 0, 0, VIEW) : new DOMRect(0, topOf(this), 0, heightOf(this))
  })
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(tell: () => void) {
        resized.push(tell)
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      readonly watched = new Set<Element>()
      constructor(tell: IntersectionObserverCallback) {
        seen.push({ tell, watched: this.watched })
      }
      observe(element: Element) {
        this.watched.add(element)
      }
      unobserve(element: Element) {
        this.watched.delete(element)
      }
      disconnect() {
        this.watched.clear()
      }
    }
  )
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  for (const name of ['clientHeight', 'scrollHeight', 'offsetHeight', 'scrollTop']) Reflect.deleteProperty(HTMLElement.prototype, name)
})

const list = () => screen.getByRole('region', { name: 'Conversation' })
const many = (from: number, count: number): Row[] => Array.from({ length: count }, (_, n) => answered(`b${String(from + n)}`, `Row ${String(from + n)}`))
const scrollTo = (top: number) => {
  offset = top
  fireEvent.scroll(list())
}
const topIs = (key: string) => topOf(document.querySelector(`[data-row="${key}"]`) as HTMLElement)
/** Every row says whether it is near what is on show. */
const settle = () =>
  act(() => {
    for (const { tell, watched } of seen) {
      const entries = [...watched].map((target) => {
        const top = topOf(target as HTMLElement)
        const isIntersecting = top < 2.5 * VIEW && top + heightOf(target as HTMLElement) > -1.5 * VIEW
        return { target, isIntersecting, boundingClientRect: target.getBoundingClientRect() }
      })
      if (entries.length > 0) tell(entries as unknown as IntersectionObserverEntry[], {} as IntersectionObserver)
    }
  })
const drawn = () => rowsIn(list()).filter(({ dataset }) => dataset.drawn === 'true').length

it('opens at its end and follows what comes, until the user scrolls up', async () => {
  const calls = actions()
  const props = chatProps({ actions: calls, conversation: talk(many(0, 20)) })
  const { rerender } = render(<Chat {...props} />)
  expect(offset).toBe(1700)
  rerender(<Chat {...props} conversation={talk(many(0, 21))} />)
  expect(offset).toBe(1800)

  scrollTo(1000)
  rerender(<Chat {...props} conversation={talk([...many(0, 23), said('mine', 'Go on')])} />)
  expect(offset).toBe(1000)
  await userEvent.click(screen.getByRole('button', { name: 'Jump to latest, 2 new' }))
  expect(calls.onLatest).toHaveBeenCalledTimes(1)
  expect(offset).toBe(2100)
  expect(screen.queryByRole('button', { name: /Jump to latest/ })).toBeNull()
})

it('keeps the row on show where it is as earlier ones come in and others change their height', () => {
  const calls = actions()
  const props = chatProps({ actions: calls, conversation: talk(many(20, 20), 'more') })
  const { rerender } = render(<Chat {...props} />)
  expect(calls.onEarlier).not.toHaveBeenCalled()
  scrollTo(430)
  expect(calls.onEarlier).toHaveBeenCalledTimes(1)
  expect(topIs('b24')).toBe(-30)
  rerender(<Chat {...props} conversation={talk(many(0, 40))} />)
  expect(topIs('b24')).toBe(-30)
  // A picture over it arrives.
  heights.set('b3', 350)
  act(() => resized.forEach((tell) => tell()))
  expect(topIs('b24')).toBe(-30)
})

it('keeps the line that is opened where it is, at the end too', async () => {
  const thought: Row = { kind: 'text', key: 'h', block: { kind: 'thinking', id: 'h', at: 1, text: 'Long.' } }
  render(<Chat {...chatProps({ conversation: talk([...many(0, 20), thought]) })} />)
  expect(topIs('h')).toBe(200)
  await userEvent.click(screen.getByRole('button', { name: 'Thought' }))
  heights.set('h', 900)
  act(() => resized.forEach((tell) => tell()))
  expect(topIs('h')).toBe(200)
})

it('goes to its end as something is sent', () => {
  const props = chatProps({ conversation: talk(many(0, 20)) })
  const { rerender } = render(<Chat {...props} />)
  scrollTo(200)
  rerender(<Chat {...props} outbox={{ ...EMPTY, sends: 1 }} />)
  expect(offset).toBe(1700)
})

it('comes back to the row that was read, after the terminal was on show', () => {
  const props = chatProps({ conversation: talk(many(0, 200)) })
  const first = render(<Chat {...props} />)
  scrollTo(5_020)
  first.unmount()
  offset = 0
  // More came meanwhile.
  render(<Chat {...props} conversation={talk(many(0, 230))} />)
  expect(topIs('b50')).toBe(-20)
})

it('draws only the rows near what is on show, and the others hold their place', () => {
  // As it is while the host is asked.
  const props = chatProps({ conversation: { phase: 'loading', rows: [], earlier: 'none' } })
  const { rerender } = render(<Chat {...props} />)
  rerender(<Chat {...props} conversation={talk(many(0, 300))} />)
  settle()
  expect(drawn()).toBeLessThan(20)
  const far = document.querySelector<HTMLElement>('[data-row="b10"]')
  expect(far?.style.height).toBe('100px')
  expect(far?.textContent).toBe('')
  scrollTo(1_000)
  settle()
  screen.getByText('Row 10')
  expect(screen.queryByText('Row 299')).toBeNull()
  expect(drawn()).toBeLessThan(20)
})

it('keeps the line being read where it is as the words take another width, however far into its row that is', () => {
  let width = 756
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => width)
  const plain = vi.mocked(HTMLElement.prototype.getBoundingClientRect).getMockImplementation()
  // A row of one paragraph, which is as high as the row.
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const row = this.closest<HTMLElement>('[data-row]')
    return row === null ? (plain?.call(this) ?? new DOMRect()) : new DOMRect(0, topOf(row), 0, heightOf(row))
  })
  heights.set('b5', 1000)
  render(<Chat {...chatProps({ conversation: talk(many(0, 20)) })} />)
  scrollTo(900)
  expect(topIs('b5')).toBe(-400)
  const takes = (to: number, height: number) => {
    width = to
    heights.set('b5', height)
    act(() => resized.forEach((tell) => tell()))
  }
  takes(700, 1200)
  expect(topIs('b5')).toBe(-480)
  takes(756, 1000)
  expect(topIs('b5')).toBe(-400)
})
