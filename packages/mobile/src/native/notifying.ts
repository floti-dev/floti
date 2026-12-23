import { watch } from '../../modules/watch/src'
import { Notifying } from '../notify/notifying'
import { CAPABILITIES } from './core'
import { deviceKey, publicPoint } from './keys'
import { hostBook } from './storage'

const numbers = (bytes: ArrayBuffer) => [...new Uint8Array(bytes)]

export const notifying = new Notifying({
  watch,
  hosts: hostBook.load,
  login: async () => ({
    sshPublicPoint: numbers(await publicPoint()),
    deviceKey: numbers(await deviceKey()),
    capabilities: CAPABILITIES
  }),
  // Without the reason, which may hold what was handed over.
  log: (what) => console.warn(`Failed ${what}`)
})

// Its own notification can turn it off.
watch?.addListener('changed', () => notifying.look())
