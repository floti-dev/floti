import { EventEmitter } from 'node:events'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { WebContents } from 'electron'
import { USED_EVERY_MS } from '../shared/ipc'
import { createLastUse, followInput, KEYS_REST_MS, KEYS_WAIT_MS } from './lastUse'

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

  it('is read from a window’s keys, presses and wheel, each once', () => {
    const contents = new EventEmitter()
    const heard: string[] = []
    followInput(contents as unknown as WebContents, (type) => heard.push(type))
    // As Electron raises them: every event as an `input-event`, and all but the wheel as another before it.
    contents.emit('before-input-event', {}, { type: 'keyDown' })
    contents.emit('input-event', {}, { type: 'rawKeyDown' })
    contents.emit('before-mouse-event', {}, { type: 'mouseDown' })
    contents.emit('input-event', {}, { type: 'mouseDown' })
    contents.emit('input-event', {}, { type: 'mouseWheel' })
    contents.emit('input-event', {}, { type: 'gestureScrollBegin' })
    expect(heard).toEqual(['keyDown', 'mouseDown', 'mouseWheel'])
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

describe('a pause in the typing', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })
  /** What `keysRest` said, or null while it waits. */
  const asked = (use: ReturnType<typeof world>['use']): (() => boolean | null) => {
    let said: boolean | null = null
    void use.keysRest().then((rested) => (said = rested))
    return () => said
  }
  /** Time passes on both clocks. */
  const pass = async (state: ReturnType<typeof world>['state'], ms: number): Promise<void> => {
    state.at += ms
    await vi.advanceTimersByTimeAsync(ms)
  }

  it('is there at once when nobody typed, or stopped long enough ago', async () => {
    const { state, use } = world()
    const first = asked(use)
    await pass(state, 0)
    expect(first()).toBe(true)
    use.input('keyDown')
    await pass(state, KEYS_REST_MS)
    const second = asked(use)
    await pass(state, 0)
    expect(second()).toBe(true)
  })

  it('comes three seconds after the last key, whatever the pointer does', async () => {
    const { state, use } = world()
    use.input('keyDown')
    const said = asked(use)
    await pass(state, KEYS_REST_MS - 1)
    use.input('rawKeyDown')
    await pass(state, KEYS_REST_MS - 1)
    use.input('mouseDown')
    expect(said()).toBeNull()
    await pass(state, 1)
    expect(said()).toBe(true)
  })

  it('is given up after thirty seconds of typing', async () => {
    const { state, use } = world()
    use.input('keyDown')
    const said = asked(use)
    for (let waited = 0; waited < KEYS_WAIT_MS; waited += 1_000) {
      expect(said()).toBeNull()
      use.input('keyDown')
      await pass(state, 1_000)
    }
    expect(said()).toBe(false)
  })
})
