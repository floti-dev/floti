import { expect, test } from 'vitest'
import type { SessionEnding } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostSession } from '../runtime/types'
import { endedAs } from './ending'

const ending = (more: Partial<SessionEnding>) =>
  ({ id: 1, status: 'exited', exitCode: 3, endedBy: 'exited', ...more }) as SessionEnding

test('a page says a crash with its code, from the list here or from the host', () => {
  const crash = { crashed: true, title: 'Session crashed', detail: 'Exited with code 3' }
  expect(endedAs({ detail: 'Exited with code 3' } as HostSession, null)).toEqual(crash)
  expect(endedAs(null, ending({}))).toEqual(crash)
})

test('a page says a session that was stopped, and one that ended', () => {
  const said = (of: SessionEnding | null) => endedAs(null, of)
  expect(said(ending({ endedBy: 'person', stopped: true }))).toEqual({ crashed: false, title: 'Session stopped', detail: null })
  expect(said(ending({ exitCode: 0 }))).toEqual({ crashed: false, title: 'Session ended', detail: null })
  expect(said(null)).toEqual({ crashed: false, title: 'Session ended', detail: null })
})
