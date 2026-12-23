import { expect, test } from 'vitest'
import type { Push, PushState, Registration } from '../../modules/push/src'
import type { SavedHost } from '../runtime/ports'
import { CODE, HOST, KNOWN, KNOWN_BY_CODE, settle } from '../runtime/testkit'
import type { HostSession } from '../runtime/types'
import { readSessionLink } from './link'
import { missingFrom, Notifying, standing } from './notifying'

class FakePush implements Push {
  now: PushState = { on: false, notifications: false, push: 'ready' }
  /** What the user answers when asked whether the app may notify. */
  lets = true
  readonly plans: unknown[] = []
  readonly asked: string[] = []
  readonly replies = new Map<string, string>()

  state = () => this.now
  use = async (plan: string) => {
    this.plans.push(JSON.parse(plan))
    this.now = { ...this.now, on: true }
  }
  off = async () => {
    this.now = { ...this.now, on: false }
  }
  registration = async (): Promise<Registration | null> => null
  again = () => void this.asked.push('again')
  askToNotify = async () => {
    this.asked.push('notify')
    this.now = { ...this.now, notifications: this.lets }
  }
  openNotifications = () => void this.asked.push('page')
  seen = () => {}
  left = () => {}
  stand = () => {}
  unsent = async (host: string, session: number) => this.replies.get(`${host}/${session}`) ?? null
  drop = async (host: string, session: number) => void this.replies.delete(`${host}/${session}`)
}

function begin() {
  const push = new FakePush()
  const hosts: SavedHost[] = [{ host: HOST, known: KNOWN }]
  const logged: string[] = []
  const notifying = new Notifying({
    push,
    hosts: async () => hosts,
    login: async () => ({ sshPublicPoint: [4], deviceKey: [7], capabilities: ['terminal'] }),
    log: (what) => logged.push(what)
  })
  return { push, hosts, notifying, logged }
}

test('turned on, it hands over the hosts and then asks to notify', async () => {
  const { push, hosts, notifying } = begin()
  hosts.push({ host: { ...HOST, id: 'new' }, known: null })
  await notifying.turn(true)
  expect(push.plans).toEqual([
    {
      sshPublicPoint: [4],
      deviceKey: [7],
      capabilities: ['terminal'],
      hosts: [
        {
          id: 'studio',
          name: 'studio',
          host: 'studio.example',
          port: 22,
          user: 'dev',
          sshHostKey: KNOWN.sshHostKey,
          flotiHostKey: KNOWN.flotiHostKey,
          flotiPath: null,
          route: null
        }
      ]
    }
  ])
  expect(push.asked).toEqual(['notify'])
  expect(notifying.state.get()).toEqual({ on: true, notifications: true, push: 'ready' })
})

test('a host by its own door is handed over with the door and its key alone', async () => {
  const { push, hosts, notifying } = begin()
  hosts.splice(0, 1, { host: { id: 'laptop', name: 'Laptop', door: CODE.door }, known: KNOWN_BY_CODE })
  await notifying.turn(true)
  expect(push.plans).toMatchObject([
    { hosts: [{ id: 'laptop', name: 'Laptop', flotiHostKey: CODE.flotiHostKey, door: CODE.door }] }
  ])
  expect(Object.keys((push.plans[0] as { hosts: object[] }).hosts[0] ?? {})).toHaveLength(4)
})

test('refused, the switch stays on and a tap goes to what is missing', async () => {
  const { push, notifying } = begin()
  push.lets = false
  await notifying.turn(true)
  expect(push.asked).toEqual(['notify'])
  expect(notifying.state.get().on).toBe(true)
  notifying.putRight()
  push.now = { on: true, notifications: true, push: 'unreachable' }
  notifying.look()
  notifying.putRight()
  expect(push.asked).toEqual(['notify', 'page', 'again'])
})

test('hosts are handed over when they change while it is on, and not otherwise', async () => {
  const { push, hosts, notifying } = begin()
  await notifying.hostsChanged()
  expect(push.plans).toHaveLength(0)
  await notifying.turn(true)
  await notifying.hostsChanged()
  expect(push.plans).toHaveLength(1)
  hosts.pop()
  await notifying.hostsChanged()
  expect(push.plans.at(-1)).toMatchObject({ hosts: [] })
  // Turned off elsewhere.
  push.now = { ...push.now, on: false }
  hosts.push({ host: HOST, known: KNOWN })
  await notifying.hostsChanged()
  expect(push.plans).toHaveLength(2)
})

test('what could not be handed over is handed over the next time', async () => {
  const { push, notifying, logged } = begin()
  const works = push.use
  await notifying.turn(true)
  await notifying.turn(false)
  push.use = () => Promise.reject(new Error('no'))
  await notifying.turn(true)
  expect(logged).toHaveLength(1)
  expect(notifying.state.get().on).toBe(false)
  push.use = works
  await notifying.turn(true)
  expect(push.plans).toHaveLength(2)
})

test('a phone without it has no switch', async () => {
  const notifying = new Notifying({ push: null, hosts: async () => [], login: () => Promise.reject(), log: () => {} })
  await notifying.turn(true)
  await notifying.hostsChanged()
  expect([notifying.available, notifying.state.get().on]).toEqual([false, false])
})

test('what stands in the way is said, and pressed where the user can put it right', () => {
  const said = (state: Partial<PushState>, os = 'android') => {
    const missing = missingFrom({ on: true, notifications: true, push: 'ready', ...state }, os)
    return missing && [missing.says, missing.press]
  }
  expect(said({})).toBeNull()
  expect(said({ on: false, notifications: false })).toBeNull()
  expect(said({ on: false, push: 'notSetUp' })).toEqual(['Push is not set up in this build.', null])
  expect(said({ on: false, push: 'noPlayServices' })).toEqual(['They need Google Play services, which this phone does not have.', null])
  expect(said({ notifications: false, push: 'unreachable' })).toEqual(['Blocked in Android settings.', 'Open settings'])
  expect(said({ push: 'unreachable' })).toEqual(['Google could not be reached.', 'Try again'])
  expect(said({ notifications: false }, 'ios')).toEqual(['Blocked in iPhone settings.', 'Open settings'])
  expect(said({ push: 'unreachable' }, 'ios')).toEqual(['Apple could not be reached.', 'Try again'])
})

test('a notification stands while its session still waits, or is at rest', () => {
  const states = ['working', 'waiting', 'idle', 'error', 'unknown'] as const
  const sessions = states.map((state, id) => ({ id, state }) as HostSession)
  sessions.push({ id: 5, state: 'working', behind: true } as HostSession)
  expect(standing(sessions)).toEqual({ needsYou: [1, 4], finished: [1, 2, 3, 4, 5] })
})

test('a reply that did not get there is kept until it is used', async () => {
  const { push, notifying } = begin()
  expect(await notifying.unsent('studio', 7)).toBeNull()
  push.replies.set('studio/7', 'go on')
  const unsent = await notifying.unsent('studio', 7)
  expect(unsent?.text).toBe('go on')
  expect(push.replies.size).toBe(1)
  unsent?.used()
  await settle()
  expect(push.replies.size).toBe(0)
})

test('a link names a session and nothing more', () => {
  expect(readSessionLink('floti://session/studio1/42')).toEqual({ hostId: 'studio1', sessionId: 42 })
  expect(readSessionLink('floti://session/studio/42/terminal')).toEqual({ hostId: 'studio', sessionId: 42, view: 'terminal' })
  for (const link of [
    'floti://session/studio/42/terminal/',
    'floti://session/studio/0',
    'floti://session/studio/4x',
    'floti://session/studio/4/stop',
    'floti://session/studio/4?say=yes',
    'floti://session/../4',
    'floti://plugin/studio/4',
    'https://session/studio/4'
  ]) {
    expect(readSessionLink(link)).toBeNull()
  }
})
