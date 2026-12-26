import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

/**
 * Gray text smoothing is drawn by the WebGL addon as
 * `patches/@xterm__addon-webgl@0.19.0.patch` changes it (`patches/README.md`).
 * Seeing it needs a real canvas, so this reads the addon the renderer bundles,
 * and fails when an addon that would ignore the setting takes its place.
 */

const ADDON_LIB = join(resolve(import.meta.dirname, '../../../../..'), 'node_modules', '@xterm', 'addon-webgl', 'lib')

describe('the WebGL renderer’s gray text', () => {
  for (const file of ['addon-webgl.mjs', 'addon-webgl.js']) {
    it(`is what every glyph is drawn through when it is on, in ${file}`, () => {
      const source = readFileSync(join(ADDON_LIB, file), 'utf8')
      expect(source).toContain('static set grayscaleText(')
      expect(source).toMatch(/_drawText\(e,t,s\)\{const n=this\._tmpCtx;\w+\.grayscaleText&&/)
      expect(source).not.toMatch(/this\._tmpCtx\.fillText\(/)
    })
  }
})
