# Patches

pnpm applies these on install (`patchedDependencies` in `pnpm-workspace.yaml`).
Change one with `pnpm patch <package>` and `pnpm patch-commit`.

## `@xterm/addon-webgl@0.19.0`

The published files are minified, so this is what the patch holds. Each is in
both builds, `addon-webgl.mjs` and `addon-webgl.js`.

- The two canvas fonts are trimmed: Chrome 150 refuses a font that starts with
  a space (`terminal.webglFont.test.ts`).
- xterm.js's own fixes to the glyph textures its terminals share, which are in
  its 0.20 betas and in no release (`terminal.webglAtlas.test.ts`):
  - [#5883](https://github.com/xtermjs/xterm.js/pull/5883),
    [#6042](https://github.com/xtermjs/xterm.js/pull/6042): four textures merged
    into one left terminals drawing from the old places.
  - [#6043](https://github.com/xtermjs/xterm.js/pull/6043): more textures than
    the GPU can bind.
  - [#6055](https://github.com/xtermjs/xterm.js/pull/6055),
    [#6351](https://github.com/xtermjs/xterm.js/pull/6351): textures cleared
    through one terminal, and a clear that did nothing.
  - [#6352](https://github.com/xtermjs/xterm.js/pull/6352): textures wiped by a
    restart of the GPU process and handed on.
  - [#5987](https://github.com/xtermjs/xterm.js/pull/5987): no mipmaps.
  - [#6069](https://github.com/xtermjs/xterm.js/pull/6069): the GPU context is
    given back when a renderer is disposed.

Drop the patch when moving to an addon release that has all of these.
