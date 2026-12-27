import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { expect, it, vi } from 'vitest'

vi.mock('electron', async () => (await import('../../test/electron')).electronFake())
const { flotiPageOf } = await import('./ipc')

it('takes a page for gone once another has taken its place, and not for a navigation that was refused', () => {
  const contents = Object.assign(new EventEmitter(), { id: 7, isDestroyed: () => false, send: () => undefined })
  const gone = vi.fn()
  flotiPageOf(contents as unknown as WebContents).onGone(gone)
  // What Chromium says of a navigation `will-navigate` goes on to refuse, and of a move within the page.
  contents.emit('did-start-navigation', { isMainFrame: true, isSameDocument: false })
  contents.emit('did-navigate-in-page')
  expect(gone).not.toHaveBeenCalled()
  contents.emit('did-navigate')
  expect(gone).toHaveBeenCalledOnce()
  contents.emit('destroyed')
  expect(gone).toHaveBeenCalledTimes(2)
})
