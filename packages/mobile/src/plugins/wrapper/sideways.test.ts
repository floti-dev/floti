// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest'
import { installSideways, type Ways } from './sideways'

/** `inner` CSS px wide in a box of 300, scrolled to `at`. */
function wide(element: Element, inner: number, at = 0) {
  Object.defineProperties(element, { scrollWidth: { value: inner }, clientWidth: { value: 300 }, scrollLeft: { value: at } })
}

/** The page of `html`, and what a finger that comes down on `#at` is said to move. */
function page(html: string, of: { inner?: number; at?: number } = {}) {
  document.body.innerHTML = html
  const root = Object.create(document.documentElement) as Element
  wide(root, of.inner ?? 300, of.at)
  const said: Ways[] = []
  const heard = new AbortController()
  const win = Object.create(window, {
    document: { value: { documentElement: document.documentElement, body: document.body, scrollingElement: root } },
    getComputedStyle: { value: (element: Element) => window.getComputedStyle(element) },
    addEventListener: {
      value: (type: string, listener: EventListener, options: AddEventListenerOptions) =>
        window.addEventListener(type, listener, { ...options, signal: heard.signal })
    }
  }) as Window & typeof globalThis
  installSideways(win, (ways) => said.push(ways))
  over.push(() => heard.abort())
  const at = document.querySelector('#at') as HTMLElement
  const touch = (type = 'touchstart') => {
    at.dispatchEvent(new Event(type, { bubbles: true, cancelable: true, composed: true }))
    return said.at(-1)
  }
  return { at, said, touch }
}

const over: (() => void)[] = []
const listen = EventTarget.prototype.addEventListener
afterEach(() => {
  for (const end of over.splice(0)) end()
  EventTarget.prototype.addEventListener = listen
  document.body.removeAttribute('style')
  document.body.replaceChildren()
})

const TABLE = '<div id="box" style="overflow-x:auto"><p id="at"></p></div>'
const box = () => document.querySelector('#box') as HTMLElement

describe('which ways a finger can move something in a page', () => {
  it('is none on a page that fits, or is a few pixels too wide', () => {
    expect(page('<p id="at"></p>').touch()).toBe('')
    expect(page('<p id="at"></p>', { inner: 312 }).touch()).toBe('')
  })

  it('is what is left of a wide page', () => {
    expect(page('<p id="at"></p>', { inner: 900 }).touch()).toBe('>')
    expect(page('<p id="at"></p>', { inner: 900, at: 300 }).touch()).toBe('<>')
    expect(page('<p id="at"></p>', { inner: 900, at: 599.5 }).touch()).toBe('<')
  })

  it('is none on a wide page that does not scroll', () => {
    document.body.style.overflowX = 'hidden'
    expect(page('<p id="at"></p>', { inner: 900 }).touch()).toBe('')
  })

  it.each([
    ['at its start', 0, 'ltr', '>'],
    ['at its end', 500, 'ltr', '<'],
    ['from right to left, at its start', 0, 'rtl', '<'],
    ['from right to left, at its end', -500, 'rtl', '>']
  ])('is what is left of a table %s', (_where, at, direction, ways) => {
    const { touch } = page(TABLE)
    box().style.direction = direction
    wide(box(), 800, at)
    expect(touch()).toBe(ways)
  })

  it('is none on what only hides the rest', () => {
    const { touch } = page(TABLE)
    box().style.overflowX = 'hidden'
    wide(box(), 800)
    expect(touch()).toBe('')
  })

  it('is both on a slider', () => {
    expect(page('<input id="at" type="range">').touch()).toBe('<>')
  })

  it('is both on what the page said it moves itself, and not on what only listens', () => {
    const { at, touch } = page('<canvas id="at"></canvas>')
    at.addEventListener('touchmove', () => undefined)
    at.addEventListener('touchmove', () => undefined, { passive: true })
    expect(touch()).toBe('')
    at.addEventListener('touchmove', () => undefined, { passive: false })
    expect(touch()).toBe('<>')
  })

  it('is both from when the page takes the finger itself', () => {
    const { at, said, touch } = page('<canvas id="at"></canvas>')
    at.addEventListener('touchmove', (event) => event.preventDefault())
    expect(touch()).toBe('')
    touch('touchmove')
    touch('touchmove')
    expect(said).toEqual(['', '<>'])
  })
})
