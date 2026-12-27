import { PixelRatio } from 'react-native'
import { type Picture, pictures } from '../../modules/pictures/src'
import { type Attachment } from '../pictures/attachment'
import { type Most, thumbMost } from '../pictures/box'
import { Loader } from '../pictures/loader'
import { Preparing } from '../pictures/preparing'
import { Cell } from '../runtime/store'
import type { HostRuntime } from '../runtime/types'
import { clock } from '../session/clock'

/** The longest side of a picture that is sent. A larger one is made smaller for the agent anyway. */
const LONGEST = 2_000

const decode = (bytes: Uint8Array, { width, height, pixels }: Most): Promise<Picture> =>
  pictures.decode(bytes, width, height, pixels)

const loaders = new WeakMap<HostRuntime, Loader<Picture>>()

/** The one loader of a host's pictures. */
export function loaderOf(host: HostRuntime): Loader<Picture> {
  let loader = loaders.get(host)
  if (!loader) {
    loader = new Loader({
      nameOf: ({ sessionId, blockId, index }) => JSON.stringify([sessionId, blockId, index]),
      ask: ({ sessionId, blockId, index }, offset) =>
        host.request('conversation:picture', { hostSessionId: sessionId, blockId, index, offset }),
      state: host.state,
      decode
    })
    loaders.set(host, loader)
  }
  return loader
}

/** One version of an artifact, which has one picture at most. */
export interface VersionAt {
  readonly artifact: string
  readonly version: number
}

const artifactLoaders = new WeakMap<HostRuntime, Loader<Picture, VersionAt>>()

/** The one loader of the pictures of a host's artifacts. */
export function artifactLoaderOf(host: HostRuntime): Loader<Picture, VersionAt> {
  let loader = artifactLoaders.get(host)
  if (!loader) {
    loader = new Loader({
      nameOf: ({ artifact, version }) => `${artifact} ${version}`,
      ask: async ({ artifact, version }) => {
        const { picture } = await host.request('artifacts:picture', { artifact, version })
        if (!picture) throw new Error('No desktop has drawn it')
        return { totalBytes: picture.body.length, body: picture.body }
      },
      state: host.state,
      decode
    })
    artifactLoaders.set(host, loader)
  }
  return loader
}

let made = 0
const preparing = new Preparing({
  prepare: async (address) => (await pictures.prepare(address, LONGEST)).body,
  // One that is left is deleted when the app starts.
  discard: (address) => void pictures.discard(address).catch(() => {}),
  clock
})

/** The picture at `address` to go with a message, made ready from now on. */
export function attachmentOf(address: string): Attachment {
  const thumb = new Cell<Picture | null>(null)
  const prepared = preparing.begin(address)
  void prepared.ready
    .then((body) => body && decode(body, thumbMost({}, PixelRatio.get())))
    // It is sent all the same.
    .then((picture) => thumb.set(picture), () => {})
  return Object.assign(prepared, { key: `picture ${++made}`, thumb })
}
