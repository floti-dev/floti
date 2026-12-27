import type { BrowserWindow, Rectangle } from 'electron'
import { expect, it } from 'vitest'
import { capturePart } from './picture'

/** A window that draws, `width` pixels to a captured part. */
function windowOf({ width = 1400, empty = false, minimized = false } = {}) {
  const captured: Rectangle[] = []
  const image = (wide: number): object => ({
    isEmpty: () => empty,
    getSize: () => ({ width: wide, height: 100 }),
    resize: (to: { width: number }) => image(to.width),
    toJPEG: () => Buffer.from(`jpeg ${String(wide)}`)
  })
  const win = {
    isDestroyed: () => false,
    isMinimized: () => minimized,
    isVisible: () => true,
    webContents: {
      capturePage: (rect: Rectangle) => {
        captured.push(rect)
        return Promise.resolve(image(width))
      }
    }
  }
  return { win: win as unknown as BrowserWindow, captured }
}
const PART = { x: 10, y: 44, width: 700, height: 500 }
const text = (bytes: Uint8Array | null): string | null => (bytes === null ? null : new TextDecoder().decode(bytes))

it('takes the part it is given, no wider than a tile needs', async () => {
  const wide = windowOf()
  expect(text(await capturePart(wide.win, PART))).toBe('jpeg 720')
  expect(wide.captured).toEqual([PART])
  expect(text(await capturePart(windowOf({ width: 400 }).win, PART))).toBe('jpeg 400')
})

it('takes nothing of a window that draws nothing, or of a part that is none', async () => {
  expect(await capturePart(null, PART)).toBeNull()
  expect(await capturePart(windowOf({ minimized: true }).win, PART)).toBeNull()
  expect(await capturePart(windowOf({ empty: true }).win, PART)).toBeNull()
  const { win, captured } = windowOf()
  for (const part of [null, {}, { ...PART, x: -1 }, { ...PART, width: 0 }, { ...PART, height: 1.5 }]) {
    expect(await capturePart(win, part)).toBeNull()
  }
  expect(captured).toEqual([])
})
