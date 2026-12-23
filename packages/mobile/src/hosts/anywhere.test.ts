import { expect, test } from 'vitest'
import { anywhereOf } from './anywhere'

const address = { key: 'aa', secret: 'bb', relays: ['https://relay.example'] }

test('the switch says what it does, and what stands in its way', () => {
  expect(anywhereOf({ address: null, joined: false, problem: null }, false)).toMatchObject({ on: false, trouble: false })
  expect(anywhereOf({ address, joined: true, problem: null }, false).line).toBe('A relay passes the traffic on and cannot read it.')
  expect(anywhereOf({ address, joined: false, problem: null }, false).line).toContain('connecting to a relay')
  expect(anywhereOf({ address, joined: false, problem: 'No socket.' }, false)).toEqual({
    on: true,
    line: 'No socket.',
    trouble: true
  })
})

test('a phone that came through the relay is told that turning it off disconnects it', () => {
  expect(anywhereOf({ address, joined: true, problem: null }, true).line).toContain('Turning this off disconnects it.')
})
