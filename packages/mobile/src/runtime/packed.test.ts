import { expect, test } from 'vitest'
import { pack, unpack } from './packed'

const at = (path: string[], ...bytes: number[]) => ({ path, bytes: new Uint8Array(bytes).buffer })

test('bytes go beside the JSON and come back to their places', () => {
  const whole = new Uint8Array([1, 2, 3, 4])
  const payload = { status: 200, args: [null, { 'a/b': whole.subarray(1, 3) }, new Uint8Array()] }
  const packed = pack(payload)
  expect(packed).toEqual({
    json: '{"status":200,"args":[null,{"a/b":null},null]}',
    bytes: [at(['args', '1', 'a/b'], 2, 3), at(['args', '2'])]
  })
  expect(unpack(packed)).toEqual({ status: 200, args: [null, { 'a/b': new Uint8Array([2, 3]) }, new Uint8Array()] })
})

test('a payload may be bytes alone, or nothing', () => {
  expect(unpack(pack(new Uint8Array([7])))).toEqual(new Uint8Array([7]))
  expect(pack(undefined)).toEqual({ json: 'null', bytes: [] })
})

test('a key called __proto__ is a key like any other', () => {
  const packed = pack(JSON.parse('{"__proto__":{"polluted":1}}'))
  expect(packed.json).toBe('{"__proto__":{"polluted":1}}')
  expect(() => unpack({ json: '{}', bytes: [at(['__proto__', 'polluted'], 1)] })).toThrow()
  expect(({} as Record<string, unknown>)['polluted']).toBeUndefined()
})

test('bytes with no place, or one that is taken, are refused', () => {
  for (const path of [['none'], ['name'], ['name', '0'], ['list', '1']])
    expect(() => unpack({ json: '{"name":"it","list":[null]}', bytes: [at(path, 1)] })).toThrow()
})
