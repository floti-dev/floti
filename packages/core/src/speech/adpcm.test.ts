import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { adpcmWriter } from './adpcm'

/** The host's reader is held to the same file, in `crates/host/src/speech/adpcm.rs`. */
const PIECES = JSON.parse(readFileSync(new URL('../../../../test/speech/adpcm.json', import.meta.url), 'utf8')) as { sound: number[]; written: string }[]

it('writes sound as the host reads it, each piece from where the last ended', () => {
  const write = adpcmWriter()
  for (const { sound, written } of PIECES) expect(Buffer.from(write(new Int16Array(sound))).toString('hex')).toBe(written)
})
