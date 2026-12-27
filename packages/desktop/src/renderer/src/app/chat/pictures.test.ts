import { expect, it, vi } from 'vitest'
import { decode, prepare, within, type Canvas } from './pictures'

const canvasOf = (width: number, height: number) =>
  ({
    measure: vi.fn(() => Promise.resolve({ width, height })),
    draw: vi.fn((_bytes: Blob, _size, type: string) => Promise.resolve(new Blob(['small'], { type })))
  }) satisfies Canvas
const png = new Blob(['whole'], { type: 'image/png' })
const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes)

it('makes a size smaller only where it must be', () => {
  expect(within({ width: 400, height: 300 }, { width: 800, height: 800, pixels: 1e6 })).toEqual({ width: 400, height: 300 })
  expect(within({ width: 4000, height: 3000 }, { width: 2000, height: 2000, pixels: 1e9 })).toEqual({ width: 2000, height: 1500 })
  expect(within({ width: 4000, height: 1000 }, { width: 8000, height: 8000, pixels: 1e6 })).toEqual({ width: 2000, height: 500 })
})

it('sends a picture the host takes as it is, and draws any other again', async () => {
  const canvas = canvasOf(400, 300)
  expect(text(await prepare(canvas, png))).toBe('whole')
  expect(text(await prepare(canvas, new Blob(['b'], { type: 'image/bmp' })))).toBe('small')
  expect(canvas.draw.mock.lastCall?.slice(1)).toEqual([{ width: 400, height: 300 }, 'image/png'])
  const large = canvasOf(6000, 3000)
  await prepare(large, new Blob(['j'], { type: 'image/jpeg' }))
  expect(large.draw.mock.lastCall?.slice(1)).toEqual([{ width: 2000, height: 1000 }, 'image/jpeg'])
})

it('draws a picture from a data address, the only kind the page lets in', async () => {
  const drawn = await decode(canvasOf(10, 5), png, { width: 100, height: 100, pixels: 1e6 })
  expect(drawn).toMatchObject({ width: 10, height: 5, url: `data:image/png;base64,${btoa('whole')}` })
})
