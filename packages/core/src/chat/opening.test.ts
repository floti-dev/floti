import { describe, expect, it } from 'vitest'
import { Opening } from './opening'

function line(open = false) {
  const moves: string[] = []
  const moving: boolean[] = []
  const opening = new Opening(open, {
    move: (to, atOnce) => moves.push(`${to}${atOnce ? ' at once' : ''}`),
    moving: (on) => moving.push(on)
  })
  return { opening, moves, moving, view: () => opening.view.get() }
}

describe('a line that opens', () => {
  it('opens, closes and opens again, each time once its height is known', () => {
    const { opening, moves, moving, view } = line()
    for (const time of [1, 2, 3]) {
      opening.press(false)
      expect(view()).toEqual({ open: true, there: true, body: time })
      expect(moves).toEqual([])
      opening.measured()
      opening.measured()
      opening.grown()
      expect(moving).toEqual([true])
      expect(moves.splice(0)).toEqual(['1'])
      opening.arrived(1)
      opening.press(false)
      expect(view()).toMatchObject({ open: false, there: true })
      expect(moves.splice(0)).toEqual(['0'])
      opening.arrived(0)
      expect(view()).toMatchObject({ open: false, there: false })
      expect(moving.splice(0)).toEqual([true, false, true, false])
    }
  })

  it('turns back when it is pressed in the middle, and rests once', () => {
    const { opening, moves, moving, view } = line()
    opening.press(false)
    opening.measured()
    opening.press(false)
    opening.press(false)
    opening.press(false)
    expect(moves).toEqual(['1', '0', '1', '0'])
    // The end of a move that another took the place of.
    opening.arrived(1)
    opening.grown()
    expect(view().there).toBe(true)
    expect(moving).toEqual([true])
    opening.arrived(0)
    expect(view()).toMatchObject({ open: false, there: false })
    expect(moving).toEqual([true, false])
  })

  it('opens after two presses that came before its height', () => {
    const { opening, moves, moving, view } = line()
    opening.press(false)
    opening.press(false)
    expect(view().there).toBe(false)
    opening.press(false)
    expect(view()).toEqual({ open: true, there: true, body: 2 })
    opening.measured()
    opening.arrived(1)
    expect(moves).toEqual(['1'])
    expect(moving).toEqual([true, false, true, false])
  })

  it('opens and closes at once with less motion', () => {
    const { opening, moves, moving, view } = line(true)
    opening.press(true)
    expect(view().there).toBe(false)
    opening.press(true)
    opening.measured()
    expect(moves).toEqual(['0 at once', '1 at once'])
    // It holds the list until it has its height.
    expect(moving).toEqual([true, false, true])
    opening.grown()
    expect(view()).toMatchObject({ open: true, there: true })
    expect(moving).toEqual([true, false, true, false])
  })

  it('leaves nothing moving when it goes in the middle', () => {
    for (const steps of [1, 2]) {
      const { opening, moving } = line()
      opening.press(false)
      if (steps > 1) opening.measured()
      opening.gone()
      opening.arrived(1)
      expect(moving).toEqual([true, false])
    }
  })
})
