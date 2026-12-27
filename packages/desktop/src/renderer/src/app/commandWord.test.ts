import { describe, expect, it } from 'vitest'
import { commandWord } from './commandWord'

describe('commandWord', () => {
  it.each([
    [{ status: 'running' }, 'running'],
    [{ status: 'exited', exitCode: 0 }, 'exited 0'],
    [{ status: 'exited', exitCode: 130 }, 'exited 130'],
    // 0xC0000005, as the host wraps it.
    [{ status: 'exited', exitCode: -1073741819 }, 'exited -1073741819'],
    [{ status: 'exited', exitCode: 2147483647, stopped: true }, 'stopped'],
    [{ status: 'lost', exitCode: null }, 'ended']
  ])('says %o is %s', (session, word) => {
    expect(commandWord(session)).toBe(word)
  })

  it('says what its program reports while it runs, and nothing of it afterwards', () => {
    expect(commandWord({ status: 'running' }, 'busy', 40)).toBe('working 40%')
    expect(commandWord({ status: 'running' }, 'waiting')).toBe('needs you')
    expect(commandWord({ status: 'exited', exitCode: 0 }, 'waiting')).toBe('exited 0')
  })
})
