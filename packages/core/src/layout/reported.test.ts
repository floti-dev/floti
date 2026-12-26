import { expect, it } from 'vitest'
import { isReportedState, reportedWord } from './reported'

it('a program reports that it works, needs the user, is at rest or has an error', () => {
  const states = ['busy', 'waiting', 'idle', 'error', 'running', 'pending', 'shell', 'ended', 'failed', null, undefined]
  expect(states.filter(isReportedState)).toEqual(['busy', 'waiting', 'idle', 'error'])
})

it('says how far it is only while it works', () => {
  expect(reportedWord('busy', 40)).toBe('working 40%')
  expect(reportedWord('busy', 0)).toBe('working 0%')
  expect(reportedWord('busy', null)).toBe('working')
  expect(reportedWord('waiting', 40)).toBe('needs you')
  expect(reportedWord('idle')).toBe('idle')
  expect(reportedWord('error')).toBe('error')
})
