import { expect, it } from 'vitest'
import type { HostRuntime } from '../../runtime/types'
import { commandsOf, commandTyped, matching, readCommands } from './commands'

const entry = (invocation: string, description: string | null = null) =>
  ({ invocation, description }) as Parameters<typeof commandsOf>[0]['commands'][number]
const names = (commands: readonly { name: string }[]) => commands.map(({ name }) => name)

it('reads a command only while nothing but its name is typed', () => {
  expect(commandTyped('/')).toBe('')
  expect(commandTyped('/rev')).toBe('rev')
  for (const other of ['', 'a /rev', '/rev ', '/rev it', '/rev\n']) expect(commandTyped(other), other).toBeNull()
})

it('lists commands and skills once each, those that begin with what is typed first', () => {
  const commands = commandsOf({ commands: [entry('review', 'Reviews'), entry('code')], skills: [entry('review'), entry('acme:code')] })
  expect(commands[2]).toEqual({ name: 'review', description: 'Reviews' })
  expect(names(matching(commands, ''))).toEqual(['acme:code', 'code', 'review'])
  expect(names(matching(commands, 'CO'))).toEqual(['code', 'acme:code'])
  expect(matching(commands, 'nothing')).toEqual([])
})

it('reads them by the session’s profile, and by its folder when it has none or it was deleted', async () => {
  const asked: unknown[] = []
  const host = (profileId: number | null) =>
    ({
      request: async (channel: string, payload: { profileId: number | null; cwd: string | null }) => {
        if (channel === 'session:list') return [{ id: 7, profileId }]
        asked.push([payload.profileId, payload.cwd])
        if (payload.profileId === 5) throw new Error('That profile no longer exists.')
        return { commands: [entry('code')], skills: [] }
      }
    }) as unknown as HostRuntime
  const session = { id: 7, folder: '/work', backend: 'claude-code' }
  for (const profileId of [null, 4, 5]) expect(names(await readCommands(host(profileId), session))).toEqual(['code'])
  expect(asked).toEqual([[null, '/work'], [4, null], [5, null], [null, '/work']])
})
