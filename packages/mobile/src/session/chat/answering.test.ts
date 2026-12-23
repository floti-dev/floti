import { describe, expect, it } from 'vitest'
import type { SessionPrompt } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { FakeClock, settle } from '../../runtime/testkit'
import { RequestFailed } from '../../runtime/types'
import { Answering, QUICK_MS, stateOf } from './answering'

const prompt = (id: string): SessionPrompt => ({ id, action: 'run', tool: 'Bash', text: 'ls', answers: ['allowOnce', 'deny'] })

function open() {
  const clock = new FakeClock()
  const asked: { what: string; answer: () => Promise<void>; fail: (error: Error) => Promise<void> }[] = []
  const answered: string[] = []
  const answering = new Answering(
    (promptId, answer) =>
      new Promise((resolve, reject) =>
        asked.push({
          what: `${promptId} ${answer}`,
          answer: () => (resolve({}), settle()),
          fail: (error) => (reject(error), settle())
        })
      ),
    ({ id }, answer) => answered.push(`${id} ${answer}`),
    clock
  )
  const state = (id = 'p') => stateOf(answering.last.get(), id)
  return { clock, asked, answered, answering, state, sent: () => asked.map(({ what }) => what) }
}

describe('answering a prompt', () => {
  it('sends one answer however often it is tapped, and is answered once the host says so', async () => {
    const { clock, asked, answered, answering, state, sent } = open()
    expect(state().standing).toBe('open')
    answering.give(prompt('p'), 'allowOnce')
    answering.give(prompt('p'), 'deny')
    await clock.step(QUICK_MS)
    answering.give(prompt('p'), 'allowOnce')
    expect(sent()).toEqual(['p allowOnce'])
    expect([state().standing, answered]).toEqual(['asked', []])
    await asked[0]?.answer()
    expect([state().standing, answered]).toEqual(['answered', ['p allowOnce']])
    await clock.step(QUICK_MS)
    answering.give(prompt('p'), 'allowOnce')
    expect(sent()).toHaveLength(1)
  })

  it('keeps the second of two quick taps from the prompt that follows', async () => {
    const { clock, asked, answering, state, sent } = open()
    answering.give(prompt('p'), 'allowOnce')
    await asked[0]?.answer()
    answering.give(prompt('q'), 'allowOnce')
    expect(state('q').standing).toBe('open')
    await clock.step(QUICK_MS)
    answering.give(prompt('q'), 'deny')
    expect(sent()).toEqual(['p allowOnce', 'q deny'])
  })

  it('keeps a tap on what was there before from the card that takes its place', async () => {
    const { clock, answering, sent } = open()
    answering.came()
    answering.give(prompt('p'), 'deny')
    expect(sent()).toEqual([])
    await clock.step(QUICK_MS)
    answering.give(prompt('p'), 'allowOnce')
    expect(sent()).toEqual(['p allowOnce'])
  })

  it('says why the host refused, for good, and never looks answered', async () => {
    const { clock, asked, answered, answering, state, sent } = open()
    answering.give(prompt('p'), 'deny')
    await asked[0]?.fail(new RequestFailed('refused', null, 'That prompt is no longer open.'))
    expect(state()).toMatchObject({ standing: 'refused', reason: 'That prompt is no longer open.' })
    await clock.step(QUICK_MS)
    answering.give(prompt('p'), 'deny')
    expect([sent(), answered]).toEqual([['p deny'], []])
  })

  it('can be answered again when no answer came back', async () => {
    const { clock, asked, answered, answering, state, sent } = open()
    answering.give(prompt('p'), 'allowOnce')
    await asked[0]?.fail(new RequestFailed('offline', null, 'the connection ended'))
    expect(state()).toMatchObject({ standing: 'unsure', reason: 'It may not have been sent.' })
    expect(answered).toEqual([])
    await clock.step(QUICK_MS)
    answering.give(prompt('p'), 'allowOnce')
    expect(state()).toMatchObject({ standing: 'asked', reason: null })
    expect(sent()).toHaveLength(2)
  })

  it('leaves the next prompt open when an earlier one’s answer comes late', async () => {
    const { clock, asked, answered, answering, state } = open()
    answering.give(prompt('p'), 'allowOnce')
    await clock.step(QUICK_MS)
    answering.give(prompt('q'), 'allowOnce')
    await asked[0]?.answer()
    expect([state('q').standing, answered]).toEqual(['asked', ['p allowOnce']])
  })
})
