/** A payload as JSON, with its byte strings beside it: each by the way to it from the top, where the JSON has a null. */
export interface Packed {
  json: string
  bytes: { path: string[]; bytes: ArrayBuffer }[]
}

type Taken = { path: string[]; bytes: Uint8Array }

/** `bytes` alone, whatever larger buffer they are a view of. */
export function buffer(bytes: Uint8Array): ArrayBuffer {
  return new Uint8Array(bytes).buffer
}

/** `payload` with its `Uint8Array`s taken out, as the core takes one. */
export function pack(payload: unknown): Packed {
  const taken: Taken[] = []
  const json = JSON.stringify(without(payload, [], taken)) ?? 'null'
  return { json, bytes: taken.map(({ path, bytes }) => ({ path, bytes: buffer(bytes) })) }
}

/** The payload, its byte strings in their places as `Uint8Array`s. */
export function unpack({ json, bytes }: Packed): unknown {
  // Its own keys only: a payload may have one called `__proto__`.
  const top: { payload: unknown } = { payload: JSON.parse(json) }
  for (const { path, bytes: value } of bytes) {
    let within: unknown = top
    let key = 'payload'
    for (const step of path) {
      within = own(within, key)
      key = step
    }
    if (own(within, key) !== null) throw new Error('The payload has no place for its bytes')
    put(within as object, key, new Uint8Array(value))
  }
  return top.payload
}

function own(within: unknown, key: string): unknown {
  if (typeof within !== 'object' || within === null) return undefined
  return Object.getOwnPropertyDescriptor(within, key)?.value
}

function put(within: object, key: string, value: unknown): void {
  Object.defineProperty(within, key, { value, configurable: true, enumerable: true, writable: true })
}

function without(value: unknown, path: string[], taken: Taken[]): unknown {
  if (value instanceof Uint8Array) {
    taken.push({ path, bytes: value })
    return null
  }
  if (Array.isArray(value)) return value.map((item, index) => without(item, [...path, String(index)], taken))
  if (typeof value !== 'object' || value === null) return value
  const copy = {}
  for (const [key, item] of Object.entries(value)) put(copy, key, without(item, [...path, key], taken))
  return copy
}
