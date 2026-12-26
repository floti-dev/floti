import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

/**
 * Every terminal of one look draws from one set of glyph textures. As 0.19.0
 * is published, a terminal goes on drawing from places in them that another
 * terminal, or its own later output, has moved: when four textures merge into
 * one, when they are cleared, and when the GPU process restarts. The screen
 * then shows other letters than its buffer holds until the pane is resized.
 *
 * `patches/@xterm__addon-webgl@0.19.0.patch` carries xterm.js's own fixes
 * (`patches/README.md` lists them). A GPU is needed to see them work, so this
 * reads the addon the renderer bundles, and fails when an addon without them
 * takes its place.
 */

const ADDON_LIB = join(resolve(import.meta.dirname, '../../../../..'), 'node_modules', '@xterm', 'addon-webgl', 'lib')

describe('the WebGL renderer’s shared glyph textures', () => {
  for (const file of ['addon-webgl.mjs', 'addon-webgl.js']) {
    const source = readFileSync(join(ADDON_LIB, file), 'utf8')

    it(`tell every terminal that draws from them when glyphs have moved, in ${file}`, () => {
      // Published, one flag says so, and the first terminal to draw takes it down for the rest.
      expect(source).not.toContain('_requestClearModel')
      expect(source).toContain('_lastPageLayoutVersion!==this._atlas.pageLayoutVersion')
    })

    it(`are not handed on once a lost GPU context has wiped them, in ${file}`, () => {
      expect(source).toMatch(/\.retired&&/)
    })

    it(`give their GPU context back when a terminal lets its renderer go, in ${file}`, () => {
      expect(source).toContain('getExtension("WEBGL_lose_context")?.loseContext()')
    })
  }
})
