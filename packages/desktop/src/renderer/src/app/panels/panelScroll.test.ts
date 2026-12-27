import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { SCROLL_TO, SCROLLED } from '../../../../shared/frameScroll'
import { bridge } from '../bridge.testkit'
import { createPanelScroll } from './panelScroll'

vi.mock('../bridge', () => import('../bridge.testkit'))

beforeEach(() => bridge.reset())
afterEach(() => document.body.replaceChildren())

const body = (): HTMLElement => document.body.appendChild(document.createElement('div'))
/** A part that scrolls, `room` px at most. */
function part(within: HTMLElement, name: string, room = 1000): HTMLElement {
  const element = document.createElement('div')
  element.className = name
  let top = 0
  Object.defineProperty(element, 'scrollTop', { get: () => top, set: (to: number) => (top = Math.min(to, room)) })
  return within.appendChild(element)
}
const scroll = (element: HTMLElement, top: number): void => {
  element.scrollTop = top
  element.dispatchEvent(new Event('scroll'))
}

it('puts back what was scrolled once it is drawn again, by Back or Forward only', async () => {
  const places = createPanelScroll()
  const first = body()
  places.follow('file:a', first)
  part(first, 'list')
  scroll(part(first, 'text'), 400)

  places.await(['file:a'])
  const again = body()
  places.follow('file:a', again)
  const text = part(again, 'text')
  await vi.waitFor(() => expect(text.scrollTop).toBe(400))

  const opened = body()
  places.follow('file:a', opened)
  const fresh = part(opened, 'text')
  opened.append('drawn')
  await new Promise<void>((resolve) => {
    new MutationObserver(() => resolve()).observe(opened, { childList: true })
    opened.append('and drawn on')
  })
  expect(fresh.scrollTop).toBe(0)
})

it('puts it back again where what is drawn goes to its own top as it comes', async () => {
  const places = createPanelScroll()
  const first = body()
  places.follow('file:a', first)
  scroll(part(first, 'text'), 400)
  for (const _ of ['once', 'and again']) {
    places.await(['file:a'])
    const again = body()
    places.follow('file:a', again)
    const drawn = new Promise<number>((resolve) => {
      const observer = new MutationObserver(() => {
        observer.disconnect()
        const [text] = again.children
        resolve(text!.scrollTop)
        scroll(text as HTMLElement, 0)
      })
      observer.observe(again, { childList: true })
    })
    const text = part(again, 'text')
    expect(await drawn).toBe(400)
    await vi.waitFor(() => expect(text.scrollTop).toBe(400))
  }
})

it('goes on as the text grows, until somebody does something there', async () => {
  const places = createPanelScroll()
  const first = body()
  places.follow('file:a', first)
  scroll(part(first, 'text'), 400)
  places.await(['file:a'])
  const again = body()
  places.follow('file:a', again)
  const short = part(again, 'text', 100)
  await vi.waitFor(() => expect(short.scrollTop).toBe(100))
  again.dispatchEvent(new Event('wheel'))
  short.scrollTop = 20
  await new Promise<void>((resolve) => {
    new MutationObserver(() => resolve()).observe(again, { childList: true })
    again.append('more')
  })
  expect(short.scrollTop).toBe(20)
})

it('hears a plugin’s page say where it is, and tells the one that comes back', async () => {
  bridge.answer('artifactView:scroll', () => [])
  const places = createPanelScroll()
  const element = body()
  places.follow('plugin-pages:notes', element)
  const load = (): HTMLIFrameElement => {
    const frame = document.createElement('iframe')
    frame.dataset['pluginFrame'] = 'plugin-page:notes/board'
    element.append(frame)
    Object.defineProperty(frame, 'src', { value: 'floti-plugin://notes/view.html' })
    vi.spyOn(frame.contentWindow!, 'postMessage')
    frame.dispatchEvent(new Event('load'))
    return frame
  }
  const parts = [{ at: 3, top: 90, left: 0 }]
  const board = load()
  await vi.waitFor(() => expect(bridge.invoked('artifactView:scroll')).toHaveLength(1))
  window.dispatchEvent(new MessageEvent('message', { source: board.contentWindow, data: { type: SCROLLED, parts } }))
  board.remove()

  places.await(['plugin-page:notes/board'])
  const back = load()
  await vi.waitFor(() => expect(back.contentWindow!.postMessage).toHaveBeenCalledWith({ type: SCROLL_TO, parts }, '*'))
})
