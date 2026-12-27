# Patches

pnpm applies these on install (`patchedDependencies` in `pnpm-workspace.yaml`).
Change one with `pnpm patch <package>` and `pnpm patch-commit`.

## `@xterm/xterm@6.0.0`

`Terminal.open` on a terminal whose element is in another window takes that
window's document as well as the window, in both builds: a drag and the release
of its button are listened for on the document. What a button held in the old
window listens to there is taken off it.

A frame or a timer that was asked for in the old window is cancelled and asked
for again in the new one. xterm asks for no second one while one is pending, and
one in a window that has closed never comes, so a terminal would stop drawing:
`RenderDebouncer`, `SelectionService`, `OverviewRulerRenderer`, the timeout of
synchronized output, and the add-on's `CursorBlinkStateManager`
(`terminal.xterm.test.ts`).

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
- A blinking cursor goes on in the window its terminal moved to, as above.
- Gray text (`WebglAddon.grayscaleText`, `terminal.webglGrayText.test.ts`),
  which is Floti's own and in no xterm.js release. A glyph is drawn twice as
  wide on a transparent canvas, halved, and given the contrast and gamma
  DirectWrite gives gray text (gamma 2.2, and contrast 3 on dark text falling to
  none on light), so it is as heavy as Windows Terminal's. The contrast is a
  setting of each PC's, `GrayscaleEnhancedContrastLevel` under
  `HKCU\Software\Microsoft\Avalon.Graphics`; 3 is that of the PC it was
  measured on, and a page cannot read it.
  A glyph with colors of its own, such as an emoji, is drawn as before.

Moving to an addon release that has the fixes above, keep the gray text.
