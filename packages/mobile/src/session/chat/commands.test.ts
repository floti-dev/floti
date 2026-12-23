import { expect, it } from 'vitest'
import type { HostRuntime } from '../../runtime/types'
import { commandIn, commandsOf, commandTyped, matching, readCommands } from './commands'

const entry = (invocation: string, description: string | null = null) =>
  ({ invocation, description }) as Parameters<typeof commandsOf>[0]['commands'][number]
const speaking = (major: number, minor: number) => ({ get: () => ({ state: 'online', welcome: { protocol: { major, minor } } }) })
const names = (commands: readonly { name: string }[]) => commands.map(({ name }) => name)

it('reads a command only while nothing but its name is typed', () => {
  expect(commandTyped('/')).toBe('')
  expect(commandTyped('/rev')).toBe('rev')
  for (const other of ['', 'a /rev', '/rev ', '/rev it', '/rev\n']) expect(commandTyped(other), other).toBeNull()
})

it('lists commands and skills once each, those that begin with what is typed first', () => {
  const commands = commandsOf({ commands: [entry('review', 'Reviews'), entry('code')], skills: [entry('review'), entry('acme:code')] })
  expect(commands[2]).toEqual({ name: 'review', aliases: [], description: 'Reviews', opensScreen: false })
  expect(names(matching(commands, ''))).toEqual(['acme:code', 'code', 'review'])
  expect(names(matching(commands, 'CO'))).toEqual(['code', 'acme:code'])
  expect(matching(commands, 'nothing')).toEqual([])
})

it('narrows the host’s list and keeps its order', () => {
  const commands = ['usage', 'code-review', 'resume', 'review'].map((name) => ({ name, aliases: [], description: null, opensScreen: false }))
  expect(names(matching(commands, ''))).toEqual(['usage', 'code-review', 'resume', 'review'])
  expect(names(matching(commands, 're'))).toEqual(['resume', 'review', 'code-review'])
})

it('knows a command that is sent, with or without more after it', () => {
  const model = { name: 'model', aliases: [], description: null, opensScreen: true }
  for (const text of ['/model', '/model opus', ' /model\n']) expect(commandIn([model], text), text).toBe(model)
  for (const text of ['', '/', '/models', 'see /model', 'model']) expect(commandIn([model], text), text).toBeNull()
})

it('finds a command by an alias as by its name, typed or sent', () => {
  const resume = { name: 'resume', aliases: ['continue'], description: null, opensScreen: true }
  const compact = { name: 'compact', aliases: [], description: null, opensScreen: false }
  const commands = [resume, compact]
  expect(commandIn(commands, '/continue')).toBe(resume)
  expect(names(matching(commands, 'cont'))).toEqual(['resume'])
  expect(names(matching(commands, 'co'))).toEqual(['resume', 'compact'])
  expect(names(matching(commands, 'n'))).toEqual(['resume'])
})

it('asks a host that lists them for the session’s commands', async () => {
  const listed = [{ name: 'model', aliases: [], description: 'Choose the model', opensScreen: true }]
  const asked: unknown[] = []
  const host = {
    state: speaking(4, 21),
    request: async (...request: unknown[]) => {
      asked.push(request)
      return listed
    }
  } as unknown as HostRuntime
  expect(await readCommands(host, { id: 7, folder: '/work', backend: 'codex' })).toEqual(listed)
  expect(asked).toEqual([['session:commands', { hostSessionId: 7 }]])
})

it('reads an older host’s by the session’s profile, and by its folder when it has none or it was deleted', async () => {
  const asked: unknown[] = []
  const host = (profileId: number | null) =>
    ({
      state: speaking(4, 20),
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
