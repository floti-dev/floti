import type { SessionRecord } from '@floti/core/types'
import { expect, it } from 'vitest'
import type { DesktopBridge } from '../../../shared/ipc'
import { askMessage, askRoute, conversationOf, giveTurn, NEW_SESSION_ROUTE } from './artifacts'

const session = (patch: Partial<SessionRecord>): SessionRecord =>
  ({ id: 7, name: 'app', label: null, title: 'CI cache', parentId: null, status: 'running', ...patch }) as SessionRecord

it('asks the session that made a version while it runs, resumes it once ended, and starts one where none is known', () => {
  const made = { session: 7, sessionTitle: 'Old title' }
  expect(askRoute(made, [session({})])).toEqual({ kind: 'live', session: 7, label: 'To CI cache' })
  expect(askRoute(made, [session({ status: 'exited' })])).toEqual({ kind: 'ended', session: 7, label: 'Resumes CI cache' })
  expect(askRoute(made, [])).toEqual({ kind: 'ended', session: 7, label: 'Resumes Old title' })
  expect(askRoute({ session: null, sessionTitle: null }, [session({})])).toBe(NEW_SESSION_ROUTE)
  expect(askRoute(undefined, [])).toBe(NEW_SESSION_ROUTE)
})

it('tells the agent which artifact and version, then the user’s words', () => {
  expect(askMessage({ id: 'ab12', title: 'Build times' }, 3, ' Sort by day. \n')).toBe(
    'Change the artifact “Build times” (ab12, version 3) and publish it as its next version:\n\nSort by day.'
  )
})

it('finds a session’s conversation in its host’s history, and says why a turn was not taken', async () => {
  const asked: unknown[] = []
  const bridge = {
    invoke: (channel: string, request: unknown) => {
      asked.push([channel, request])
      return channel === 'history:sessions'
        ? Promise.resolve({ sessions: [{ sessionId: 'a', hostSessionId: 3 }, { sessionId: 'b', hostSessionId: 7 }] })
        : Promise.reject(new Error('This host does not know that session.'))
    }
  } as unknown as DesktopBridge
  expect(await conversationOf(bridge, 7)).toMatchObject({ sessionId: 'b' })
  expect(await conversationOf(bridge, 8)).toBeNull()
  expect(await giveTurn(bridge, 7, 'Sort by day.')).toBe('This host does not know that session.')
  expect(asked.at(-1)).toEqual(['session:enqueue', { hostSessionId: 7, text: 'Sort by day.' }])
})
