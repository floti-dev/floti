import { expect, it, vi } from 'vitest'
import { settle } from '../runtime/testkit'
import { openMicrophone } from './microphone'

/** A phone's microphone, which has `rest` to give as it is closed. */
function phone(rest: Uint8Array[] = []) {
  const heard: Uint8Array[] = []
  let isOver = false
  let tell = () => {}
  const native = {
    open: vi.fn(() => Promise.resolve(3)),
    async next(): Promise<Uint8Array | null> {
      while (heard.length === 0 && !isOver) await new Promise<void>((told) => (tell = told))
      return heard.shift() ?? null
    },
    close: vi.fn(() => {
      if (!isOver) heard.push(...rest)
      isOver = true
      tell()
    })
  }
  const hear = (piece: Uint8Array) => {
    heard.push(piece)
    tell()
  }
  const take = () => {
    isOver = true
    tell()
  }
  return { native, hear, take }
}

it('hands on what it hears, and the last of it as it closes', async () => {
  const { native, hear } = phone([new Uint8Array([3, 0])])
  const onPiece = vi.fn()
  const onGone = vi.fn()
  const microphone = await openMicrophone(native, { onPiece, onGone }, new AbortController().signal)
  // Where the phone puts it may begin at an odd byte.
  hear(new Uint8Array([9, 1, 0, 255, 255]).subarray(1))
  await settle()
  expect(onPiece).toHaveBeenLastCalledWith(new Int16Array([1, -1]))
  await microphone.close()
  expect(onPiece).toHaveBeenLastCalledWith(new Int16Array([3]))
  expect(onGone).not.toHaveBeenCalled()
})

it('says that it is gone when the phone takes it, as for a call', async () => {
  const { native, take } = phone()
  const onGone = vi.fn()
  await openMicrophone(native, { onPiece: vi.fn(), onGone }, new AbortController().signal)
  take()
  await settle()
  expect(onGone).toHaveBeenCalledOnce()
})

it('is closed at once when the talk is thrown away, open or on its way', async () => {
  const onGone = vi.fn()
  const { native } = phone()
  const open = new AbortController()
  await openMicrophone(native, { onPiece: vi.fn(), onGone }, open.signal)
  open.abort()
  expect(native.close).toHaveBeenCalledExactlyOnceWith(3)
  const late = phone()
  const onItsWay = new AbortController()
  const opening = openMicrophone(late.native, { onPiece: vi.fn(), onGone }, onItsWay.signal)
  onItsWay.abort()
  await opening
  expect(late.native.close).toHaveBeenCalledExactlyOnceWith(3)
  await settle()
  expect(onGone).not.toHaveBeenCalled()
})

it('says why it cannot be used', async () => {
  const { native } = phone()
  native.open.mockRejectedValue(new Error('ERR_MICROPHONE'))
  await expect(openMicrophone(native, { onPiece: vi.fn(), onGone: vi.fn() }, new AbortController().signal)).rejects.toThrow('Another app may be using it.')
})
