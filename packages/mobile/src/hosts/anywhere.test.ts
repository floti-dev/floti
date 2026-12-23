import { expect, test } from 'vitest'
import { RequestFailed } from '../runtime/types'
import { anywhereOf, turnOff } from './anywhere'

const address = { key: 'aa', secret: 'bb', relays: ['https://relay.example'] }

test('the switch says what it waits for, and what stands in its way', () => {
  expect(anywhereOf({ address: null, joined: false, problem: null })).toEqual({ on: false, line: null, trouble: false })
  expect(anywhereOf({ address, joined: true, problem: null })).toEqual({ on: true, line: null, trouble: false })
  expect(anywhereOf({ address, joined: false, problem: null }).line).toBe('Connecting to a relay…')
  expect(anywhereOf({ address, joined: false, problem: 'No socket.' })).toEqual({
    on: true,
    line: 'No socket.',
    trouble: true
  })
})

test('turned off is turned off where that cut the connection, and any other failure is one', async () => {
  const failing = (kind: 'offline' | 'refused') => ({ request: () => Promise.reject(new RequestFailed(kind, null, 'no')) })
  await expect(turnOff(failing('offline'))).resolves.toBeUndefined()
  await expect(turnOff(failing('refused'))).rejects.toThrow('no')
})
