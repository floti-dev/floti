import { expect, test } from 'vitest'
import { anywhereOf } from './anywhere'

const address = { key: 'aa', secret: 'bb', relays: ['https://relay.example'] }

test('the switch says what it does, and what stands in its way', () => {
  expect(anywhereOf({ address: null, joined: false, problem: null })).toMatchObject({ on: false, trouble: false })
  expect(anywhereOf({ address, joined: true, problem: null }).line).toContain('A relay passes the traffic on and cannot read it.')
  expect(anywhereOf({ address, joined: false, problem: null }).line).toContain('connecting to a relay')
  expect(anywhereOf({ address, joined: false, problem: 'No socket.' })).toEqual({
    on: true,
    line: 'No socket.',
    trouble: true
  })
})

test('turning it off is said to disconnect a phone that came this way', () => {
  expect(anywhereOf({ address, joined: true, problem: null }).line).toContain('Turning this off disconnects a phone that came this way.')
})
