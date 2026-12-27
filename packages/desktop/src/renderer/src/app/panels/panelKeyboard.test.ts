import { floatAt, overlayMounted } from '@floti/ui'
import { beforeEach, expect, it, vi } from 'vitest'
import { keyboardToPanel } from './panelKeyboard'

const drawn = (id: string, body: string): void => {
  document.body.innerHTML = `<button id="rail"></button><section data-panel="${id}" data-panel-focused tabindex="-1"><button id="zoom"></button><div class="pane-body">${body}</div></section>`
}
const focused = (): string => document.activeElement?.id ?? ''

beforeEach(() => void vi.stubGlobal('requestAnimationFrame', (run: () => void) => run()))

it('goes to the terminal, the plugin’s page or the panel itself', () => {
  for (const [body, to] of [
    ['<div class="xterm"><textarea id="terminal"></textarea></div>', 'terminal'],
    ['<iframe id="plugin" data-plugin-frame="p"></iframe>', 'plugin']
  ] as const) {
    drawn('session:1', body)
    document.getElementById('zoom')?.focus()
    keyboardToPanel(() => false)
    expect(focused()).toBe(to)
  }
  drawn('file:a', '')
  keyboardToPanel(() => false)
  expect(document.activeElement).toBe(document.querySelector('[data-panel]'))
})

it('goes to a web page by main, and to its panel while it shows nothing', () => {
  drawn('browser:3', '<input id="address">')
  const focusPage = vi.fn(() => true)
  keyboardToPanel(focusPage)
  expect(focusPage).toHaveBeenCalledWith(3)
  expect(document.activeElement).toBe(document.body)
  keyboardToPanel(() => false)
  expect(document.activeElement).toBe(document.querySelector('[data-panel]'))
})

it('leaves it in what the panel shows, and with a dialog', () => {
  drawn('artifact:1', '<iframe id="artifact"></iframe>')
  document.getElementById('artifact')?.focus()
  keyboardToPanel(() => false)
  expect(focused()).toBe('artifact')
  document.getElementById('rail')?.focus()
  const gone = overlayMounted()
  keyboardToPanel(() => false)
  gone()
  expect(focused()).toBe('rail')
})

it('stays off a web page something floats over, which is a still', () => {
  drawn('browser:3', '')
  document.querySelector('[data-panel]')!.getBoundingClientRect = () => new DOMRect(0, 0, 100, 100)
  const over = floatAt({ x: 50, y: 50, width: 100, height: 100 })
  const focusPage = vi.fn(() => true)
  keyboardToPanel(focusPage)
  over.remove()
  expect(focusPage).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(document.querySelector('[data-panel]'))
})
