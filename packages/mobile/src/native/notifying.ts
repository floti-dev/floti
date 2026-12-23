import { push } from '../../modules/push/src'
import { Notifying, standing } from '../notify/notifying'
import type { PushSide } from '../runtime/ports'
import { CAPABILITIES } from './core'
import { deviceKey, publicPoint } from './keys'
import { hostBook } from './storage'

const numbers = (bytes: ArrayBuffer) => [...new Uint8Array(bytes)]

export const notifying = new Notifying({
  push,
  hosts: hostBook.load,
  login: async () => ({
    sshPublicPoint: numbers(await publicPoint()),
    deviceKey: numbers(await deviceKey()),
    capabilities: CAPABILITIES
  }),
  // Without the reason, which may hold what was handed over.
  log: (what) => console.warn(`Failed ${what}`)
})

// Its address comes on its own, and a reply is found not to have got there.
push?.addListener('changed', () => notifying.told())

const sideOf = (from: NonNullable<typeof push>): PushSide => ({
  async registration() {
    const registration = await from.registration()
    if (!registration) return null
    const { kind, value, key } = registration
    return { address: { kind, value }, key }
  },
  subscribe: (changed) => void from.addListener('changed', changed),
  stand(host, sessions) {
    const { needsYou, finished } = standing(sessions)
    from.stand(host, needsYou, finished)
  }
})

/** What the hosts are told of it. */
export const pushSide: PushSide | null = push && sideOf(push)
