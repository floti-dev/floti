import { describe, expect, it } from 'vitest'
import { FakeClock, settle } from '../../runtime/testkit'
import { type HostSession, RequestFailed, type SessionState } from '../../runtime/types'
import { AGAIN_MS, offersStop, Stop } from './stop'

const doing = (state: SessionState) => ({ state }) as HostSession

function open(answer: () => Promise<{ interrupted: boolean }>) {
  const clock = new FakeClock()
  let asked = 0
  const stop = new Stop(() => {
    asked++
    return answer()
  }, clock)
  return { clock, stop, asked: () => asked }
}

describe('Stop', () => {
  it('is there while the agent works, whatever is in the box, and not while it asks something', () => {
    expect(offersStop(doing('working'), true, 'ready')).toBe(true)
    expect(offersStop(doing('working'), true, 'held')).toBe(true)
    for (const state of ['waiting', 'idle', 'error'] as const) expect(offersStop(doing(state), true, 'ready')).toBe(false)
    expect(offersStop(doing('working'), false, 'ready')).toBe(false)
    expect(offersStop(null, true, 'ready')).toBe(false)
  })

  it('asks once however often it is pressed, until the turn is another', async () => {
    const { stop, asked } = open(async () => ({ interrupted: true }))
    stop.press()
    stop.press()
    await settle()
    // The host answered, and the session has not said yet that it stopped.
    stop.press()
    expect(asked()).toBe(1)
    stop.turned()
    stop.press()
    expect(asked()).toBe(2)
  })

  it('can be pressed again when the agent goes on all the same', async () => {
    const { clock, stop, asked } = open(async () => ({ interrupted: true }))
    stop.press()
    await settle()
    await clock.step(AGAIN_MS)
    stop.press()
    expect(asked()).toBe(2)
  })

  it('can be pressed again at once when nothing was stopped, or no answer came', async () => {
    const { stop, asked } = open(async () => ({ interrupted: false }))
    stop.press()
    await settle()
    expect(stop.standing.get()).toBe('ready')
    const away = open(() => Promise.reject(new RequestFailed('offline', null, 'away')))
    away.stop.press()
    await settle()
    expect(away.stop.standing.get()).toBe('ready')
    expect([asked(), away.asked()]).toEqual([1, 1])
  })

  it('goes for good once the host refused it', async () => {
    const { stop } = open(() => Promise.reject(new RequestFailed('refused', null, 'no key for it')))
    stop.press()
    await settle()
    stop.turned()
    expect(offersStop(doing('working'), true, stop.standing.get())).toBe(false)
  })
})
