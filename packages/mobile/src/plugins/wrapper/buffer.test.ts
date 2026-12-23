import { describe, expect, it } from 'vitest'
import { fromBuffer, toBuffer } from './buffer'

describe('a message between the app and the wrapper page', () => {
  it('is what it was on the other side, bytes in their places', () => {
    const message = {
      t: 'call',
      args: [{ body: new Uint8Array([1, 200, 0]), url: 'https://example.com' }, null, new Uint8Array()],
      active: true
    }
    expect(fromBuffer(toBuffer(message))).toEqual(message)
  })

  it('takes nothing a page wrote for bytes', () => {
    const forged = { args: [{ path: [0], at: 0, bytes: 3 }, { $bytes: 0 }, '__proto__'] }
    expect(fromBuffer(toBuffer(forged))).toEqual(forged)
  })
})
