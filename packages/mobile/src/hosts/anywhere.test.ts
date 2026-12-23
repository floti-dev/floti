import { expect, test } from 'vitest'
import { anywhereOf } from './anywhere'

const address = { key: 'aa', secret: 'bb', relays: ['https://relay.example'] }

test('the switch says what it waits for, and what stands in its way', () => {
  expect(anywhereOf({ address: null, joined: false, problem: null })).toEqual({ on: false, line: null, trouble: false })
  expect(anywhereOf({ address, joined: true, problem: null })).toEqual({ on: true, line: null, trouble: false })
  expect(anywhereOf({ address, joined: false, problem: null }).line).toBe('Connecting to the relay…')
  expect(anywhereOf({ address, joined: false, problem: 'No socket.' })).toEqual({
    on: true,
    line: 'No socket.',
    trouble: true
  })
})
