import { PixelRatio } from 'react-native'
import { type Picture, pictures } from '../../modules/pictures/src'
import { type Attachment } from '../pictures/attachment'
import { type Most, thumbMost } from '../pictures/box'
import { Loader } from '../pictures/loader'
import { Cell } from '../runtime/store'
import type { HostRuntime } from '../runtime/types'

/** The longest side of a picture that is sent. A larger one is made smaller for the agent anyway. */
const LONGEST = 2_000

const decode = (bytes: Uint8Array, { width, height, pixels }: Most): Promise<Picture> =>
  pictures.decode(bytes, width, height, pixels)

const loaders = new WeakMap<HostRuntime, Loader<Picture>>()

/** The one loader of a host's pictures. */
export function loaderOf(host: HostRuntime): Loader<Picture> {
  let loader = loaders.get(host)
  if (!loader) {
    loader = new Loader({ ask: (piece) => host.request('conversation:picture', piece), state: host.state, decode })
    loaders.set(host, loader)
  }
  return loader
}

let made = 0
/** One is made ready at a time: a photo takes much memory as it is read. */
let last: Promise<unknown> = Promise.resolve()

/** The picture at `address` to go with a message, made ready from now on. */
export function attachmentOf(address: string): Attachment {
  const thumb = new Cell<Picture | null>(null)
  const ready = last.then(() => pictures.prepare(address, LONGEST)).then(
    ({ body }) => body,
    () => null
  )
  last = ready
  void ready
    .then((body) => body && decode(body, thumbMost({}, PixelRatio.get())))
    // It is sent all the same.
    .then((picture) => thumb.set(picture), () => {})
  return { key: `picture ${++made}`, thumb, ready }
}
