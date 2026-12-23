import { describe, expect, it } from 'vitest'
import { createLastUse, USED_EVERY_MS } from './lastUse'

function world() {
  const state = { at: 1_000, inFront: true, used: 0 }
  const use = createLastUse({
    now: () => state.at,
    inFront: () => state.inFront,
    used: () => {
      state.used += 1
    }
  })
  return { state, use }
}

describe('the last use of Floti on this computer', () => {
  it('is said with a key, a press or the wheel, at most once a minute', () => {
    const { state, use } = world()
    use.input('keyDown')
    use.input('mouseDown')
    state.at += USED_EVERY_MS - 1
    use.input('mouseWheel')
    expect(state.used).toBe(1)
    state.at += 1
    use.input('mouseWheel')
    expect(state.used).toBe(2)
  })

  it('is said at once with input after the window came to the front, and not by its coming there', () => {
    const { state, use } = world()
    use.input('mouseDown')
    use.front()
    expect(state.used).toBe(1)
    use.input('mouseDown')
    expect(state.used).toBe(2)
  })

  it('is not a window in front with no input, the pointer’s moves, or input while it is not in front', () => {
    const { state, use } = world()
    use.front()
    for (const type of ['mouseMove', 'mouseEnter', 'mouseLeave', 'mouseUp', 'keyUp', 'char']) use.input(type)
    state.inFront = false
    use.input('mouseWheel')
    expect(state.used).toBe(0)
  })
})
