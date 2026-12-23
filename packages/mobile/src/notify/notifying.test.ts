import { expect, test } from 'vitest'
import type { Allowed, Watch } from '../../modules/watch/src'
import type { SavedHost } from '../runtime/ports'
import { HOST, KNOWN } from '../runtime/testkit'
import { readSessionLink } from './link'
import { Notifying } from './notifying'

class FakeWatch implements Watch {
  now: Allowed = { on: false, notifications: false, unrestricted: false }
  /** What the user answers when asked whether the app may notify. */
  lets = true
  readonly plans: unknown[] = []
  readonly asked: string[] = []

  allowed = () => this.now
  watch = async (plan: string) => {
    this.plans.push(JSON.parse(plan))
    this.now = { ...this.now, on: true }
  }
  off = async () => {
    this.now = { ...this.now, on: false }
  }
  askToNotify = async () => {
    this.asked.push('notify')
    this.now = { ...this.now, notifications: this.lets }
  }
  askToRun = () => void this.asked.push('run')
  openNotifications = () => void this.asked.push('page')
  seen = () => {}
}

function begin() {
  const watch = new FakeWatch()
  const hosts: SavedHost[] = [{ host: HOST, known: KNOWN }]
  const logged: string[] = []
  const notifying = new Notifying({
    watch,
    hosts: async () => hosts,
    login: async () => ({ sshPublicPoint: [4], deviceKey: [7], capabilities: ['terminal'] }),
    log: (what) => logged.push(what)
  })
  return { watch, hosts, notifying, logged }
}

test('turned on, it hands over the hosts and then asks for what is missing', async () => {
  const { watch, hosts, notifying } = begin()
  hosts.push({ host: { ...HOST, id: 'new' }, known: null })
  await notifying.turn(true)
  expect(watch.plans).toEqual([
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
  expect(watch.asked).toEqual(['notify', 'run'])
  expect(notifying.allowed.get()).toEqual({ on: true, notifications: true, unrestricted: false })
})

test('refused, the switch stays on and a tap goes to what is missing', async () => {
  const { watch, notifying } = begin()
  watch.lets = false
  await notifying.turn(true)
  expect(watch.asked).toEqual(['notify'])
  expect(notifying.allowed.get().on).toBe(true)
  notifying.putRight()
  watch.now = { ...watch.now, notifications: true }
  notifying.look()
  notifying.putRight()
  expect(watch.asked).toEqual(['notify', 'page', 'run'])
})

test('hosts are handed over when they change while it is on, and not otherwise', async () => {
  const { watch, hosts, notifying } = begin()
  await notifying.hostsChanged()
  expect(watch.plans).toHaveLength(0)
  await notifying.turn(true)
  await notifying.hostsChanged()
  expect(watch.plans).toHaveLength(1)
  hosts.pop()
  await notifying.hostsChanged()
  expect(watch.plans.at(-1)).toMatchObject({ hosts: [] })
  // Turned off from its own notification.
  watch.now = { ...watch.now, on: false }
  hosts.push({ host: HOST, known: KNOWN })
  await notifying.hostsChanged()
  expect(watch.plans).toHaveLength(2)
})

test('what could not be handed over is handed over the next time', async () => {
  const { watch, notifying, logged } = begin()
  const works = watch.watch
  await notifying.turn(true)
  await notifying.turn(false)
  watch.watch = () => Promise.reject(new Error('no'))
  await notifying.turn(true)
  expect(logged).toHaveLength(1)
  expect(notifying.allowed.get().on).toBe(false)
  watch.watch = works
  await notifying.turn(true)
  expect(watch.plans).toHaveLength(2)
})

test('a phone without it has no switch', async () => {
  const notifying = new Notifying({ watch: null, hosts: async () => [], login: () => Promise.reject(), log: () => {} })
  await notifying.turn(true)
  await notifying.hostsChanged()
  expect([notifying.available, notifying.allowed.get().on]).toEqual([false, false])
})

test('a link names a session and nothing more', () => {
  expect(readSessionLink('floti://session/studio1/42')).toEqual({ hostId: 'studio1', sessionId: 42 })
  for (const link of [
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
