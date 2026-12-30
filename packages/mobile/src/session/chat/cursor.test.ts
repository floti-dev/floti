import { expect, it } from 'vitest'
import { Outbox } from '../../../../core/src/chat/outbox'
import { Cell } from '../../runtime/store'
import { Cursor } from './cursor'

const box = () =>
  new Outbox(
    {
      state: new Cell({ state: 'online' }),
      sessions: new Cell({ list: [{ id: 1 }], current: true }),
      request: () => new Promise(() => {}),
      here: () => () => true
    } as unknown as ConstructorParameters<typeof Outbox>[0],
    1
  )

it('is where the user left it, for as long as the draft is the one it stood in', () => {
  const outbox = box()
  const cursor = new Cursor()
  const say = (words: string) => outbox.say(words, cursor.in(outbox))
  outbox.write('Load now')
  expect(cursor.in(outbox)).toBeUndefined()
  cursor.moved(outbox, { start: 4, end: 4 })
  say('them')
  expect(outbox.view.get().draft).toBe('Load them now')
  // The box put the cursor there, and the user went on.
  cursor.moved(outbox, { start: 0, end: 0 })
  outbox.write('So Load them now')
  cursor.typed(outbox)
  cursor.moved(outbox, { start: 2, end: 2 })
  say('then')
  expect(outbox.view.get().draft).toBe('So then Load them now')
})

it('says nothing once the draft was sent or changed from elsewhere, or for another session', () => {
  const [outbox, other] = [box(), box()]
  const cursor = new Cursor()
  outbox.write('Load now')
  cursor.moved(outbox, { start: 4, end: 4 })
  other.write('Load now')
  expect(cursor.in(other)).toBeUndefined()
  outbox.restore('A reply.', () => {})
  outbox.say('them.', cursor.in(outbox))
  expect(outbox.view.get().draft).toBe('Load now\n\nA reply. them.')
  cursor.moved(outbox, { start: 4, end: 4 })
  outbox.send()
  outbox.write('Next')
  outbox.say('them.', cursor.in(outbox))
  expect(outbox.view.get().draft).toBe('Next them.')
})
