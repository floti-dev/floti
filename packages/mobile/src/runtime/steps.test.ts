import { expect, test } from 'vitest'
import { chatLine, inFull, inShort } from './steps'

test('a connection says where its time went, in three parts and in every step', () => {
  const times = { lookup: 20, tcp: 780, keyExchange: 100, signIn: 200, floti: 150, welcome: 50, list: 100 }
  expect(inShort({ connected: true, times })).toBe('Connected in 1.4 s: network 0.8, sign-in 0.3, Floti 0.3')
  expect(inFull({ connected: true, times })).toBe(
    'Connected in 1.4 s: name lookup 0.0, TCP 0.8, key exchange 0.1, sign-in 0.2, Floti 0.1, welcome 0.1, session list 0.1'
  )
})

test('one that failed says the step it was in, and one that began none says nothing', () => {
  const times = { lookup: 0, tcp: 30_000, keyExchange: undefined }
  expect(inShort({ connected: false, times })).toBe('Failed at network after 30.0 s: network 30.0')
  expect(inFull({ connected: false, times })).toBe('Failed at TCP after 30.0 s: name lookup 0.0, TCP 30.0')
  expect(inShort({ connected: false, times: {} })).toBeNull()
})

test('what came is said after the times', () => {
  expect(inShort({ connected: true, times: { floti: 400 }, bytes: 21_400 })).toBe('Connected in 0.4 s: Floti 0.4, 21 KB')
  expect(chatLine({ ms: 2_200, bytes: 46_000 })).toBe('Chat in 2.2 s, 46 KB')
})
