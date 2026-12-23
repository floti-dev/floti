import { pack, unpack } from '../../runtime/packed'

/**
 * A message between the app and its wrapper page, as one buffer: the length of
 * the JSON, the JSON, then each of its byte strings after its length. A page's
 * fetch can carry megabytes, which as text would cost several times that.
 */
export function toBuffer(message: unknown): ArrayBuffer {
  const { json, bytes } = pack(message)
  const head = new TextEncoder().encode(JSON.stringify({ json, paths: bytes.map(({ path }) => path) }))
  const parts = [head, ...bytes.map((each) => new Uint8Array(each.bytes))]
  const whole = new Uint8Array(parts.reduce((length, part) => length + 4 + part.length, 0))
  const view = new DataView(whole.buffer)
  let at = 0
  for (const part of parts) {
    view.setUint32(at, part.length)
    whole.set(part, at + 4)
    at += 4 + part.length
  }
  return whole.buffer
}

/** The message in `buffer`. Throws for anything `toBuffer` did not make. */
export function fromBuffer(buffer: ArrayBuffer): unknown {
  const view = new DataView(buffer)
  const parts: ArrayBuffer[] = []
  for (let at = 0; at < buffer.byteLength; ) {
    const end = at + 4 + view.getUint32(at)
    if (end > buffer.byteLength) throw new Error('A message was cut short')
    parts.push(buffer.slice(at + 4, end))
    at = end
  }
  const [head, ...rest] = parts
  const { json, paths } = JSON.parse(new TextDecoder().decode(head)) as { json: string; paths: string[][] }
  if (paths.length !== rest.length) throw new Error('A message was cut short')
  return unpack({ json, bytes: rest.map((bytes, index) => ({ path: paths[index] ?? [], bytes })) })
}
