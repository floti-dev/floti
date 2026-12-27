import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { expect, it } from 'vitest'
import { followPresses, pressedAgo } from './presses'

it('says how long ago a button was pressed in a window or a frame of it', () => {
  const contents = new EventEmitter() as unknown as WebContents
  let now = 1000
  followPresses(contents, () => now)
  contents.emit('before-mouse-event', {}, { type: 'mouseMove' })
  expect(pressedAgo(contents, () => now)).toBeNull()
  contents.emit('before-mouse-event', {}, { type: 'mouseDown' })
  now = 1200
  contents.emit('before-mouse-event', {}, { type: 'mouseUp' })
  expect(pressedAgo(contents, () => now)).toBe(200)
})

it('keeps a press in a panel’s window for the window that draws it', () => {
  const [panel, floti] = [new EventEmitter(), new EventEmitter()] as unknown as [WebContents, WebContents]
  followPresses(panel, () => 1000, floti)
  panel.emit('before-mouse-event', {}, { type: 'mouseDown' })
  expect(pressedAgo(floti, () => 1200)).toBe(200)
  expect(pressedAgo(panel, () => 1200)).toBeNull()
})
