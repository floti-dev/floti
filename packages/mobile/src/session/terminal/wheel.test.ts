import { describe, expect, it } from 'vitest'
import { type WheelMode, wheeledBy } from './wheel'

const sent = (steps: number, wheel: WheelMode, col = 5, row = 7, applicationArrows = false) =>
  [...wheeledBy({ steps, col, row }, { wheel, applicationArrows, bracketedPaste: false })]
const text = (of: string) => [...new TextEncoder().encode(of)]

describe('a step of the wheel', () => {
  it('is a report in numbers where the program asked for those', () => {
    expect(sent(2, 'sgr')).toEqual(text('\x1b[<64;5;7M\x1b[<64;5;7M'))
    expect(sent(-1, 'sgr', 300, 7)).toEqual(text('\x1b[<65;300;7M'))
  })

  it('is one of bytes or characters in the older encodings', () => {
    expect(sent(1, 'bytes', 100, 7)).toEqual([27, 91, 77, 96, 132, 39])
    expect(sent(-1, 'bytes', 300, 7)).toEqual([27, 91, 77, 97, 255, 39])
    expect(sent(1, 'utf8', 100, 7)).toEqual([27, 91, 77, 96, 0xc2, 0x84, 39])
  })

  it('is an arrow key for a program that takes no mouse, and nothing where it wants neither', () => {
    expect(sent(2, 'arrows')).toEqual(text('\x1b[A\x1b[A'))
    expect(sent(-1, 'arrows', 5, 7, true)).toEqual(text('\x1bOB'))
    expect(sent(3, 'ignored')).toEqual([])
  })
})
