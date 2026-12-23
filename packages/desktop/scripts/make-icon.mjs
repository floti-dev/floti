/**
 * Makes the app icon: the ship's dragon alone, white on the app's dark ground,
 * cut from the brand's colour mark (`assets/brand/mark-colour.svg`) by
 * `dragon-art.mjs`. It writes the art to `assets/brand/icon-dragon.svg` and
 * `icon-dragon-circle.svg`, and from it:
 *
 * - `build/icon-<size>.png`, `icon.png` and `icon.ico`, on a circle, for
 *   Windows, Linux and the host's tray;
 * - `build/icon.icns`, on a rounded square, for macOS;
 * - the phone's icons and splash, in `packages/mobile/assets`;
 * - `build/preview.png`, 16 to 48px at their real size and magnified on a dark
 *   and a light taskbar.
 *
 * Each size is rendered from the vector by a headless Chrome (Edge, then
 * Playwright's own Chromium, when Chrome is not installed). The ICO and ICNS
 * are packed here, with nothing beyond Node.
 *
 * Run with `pnpm icon` when the artwork changes and commit the result; it is
 * not part of the build.
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from '@playwright/test'
import { bareDragon, circleIcon, squareIcon } from './dragon-art.mjs'

const HERE = dirname(fileURLToPath(import.meta.url))
const BUILD = join(HERE, '..', 'build')
const BRAND = join(HERE, '..', '..', '..', 'assets', 'brand')
const MOBILE = join(HERE, '..', '..', 'mobile', 'assets')

/** 256 must be present - electron-builder rejects an icon without it. */
const SIZES = [16, 24, 32, 48, 64, 128, 256]

/**
 * What the sizes up to 24px show: the head closer, so the horns, the mouth and
 * the eye each have pixels of their own.
 */
const SMALL_WINDOW = [186, 57, 91]
const isSmall = (size) => size <= 24

/**
 * Android draws an adaptive icon's foreground on a 108dp canvas, shows at most
 * the middle 72dp of it and promises only the middle 66dp circle. This window
 * puts the head inside that circle, and the ship's hull below the neck outside
 * the mask.
 */
const ANDROID_WINDOW = [145.5, 19.5, 171]
const PHONE_SIZE = 1024

/**
 * The share of the canvas a macOS app icon's artwork takes. Apple's icon grid
 * puts the body in an 824px square centred on the 1024px canvas, and the Dock
 * and Finder draw every app's icon at the canvas size, so artwork that fills
 * the canvas the way the Windows icon does stands visibly larger than the icons
 * beside it.
 */
const MAC_FILL = 824 / 1024

/** The corner of a macOS app icon's body, as a share of its side. */
const MAC_CORNER = 0.225

const dataUrl = (svg) => `data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}`

/** A page showing `body`, with no margin and no background of its own. */
const page = (body) =>
  `<!doctype html><html><head><style>html,body{margin:0;background:transparent}img{display:block}</style></head><body>${body}</body></html>`

/**
 * Chrome, then Edge, then the Chromium Playwright installs: the first that is
 * installed. Any other failure to start is a real one and is thrown.
 */
async function launch() {
  for (const channel of ['chrome', 'msedge']) {
    try {
      return await chromium.launch({ channel })
    } catch (error) {
      // Playwright's own wording for a channel with no browser on this machine.
      const missing = error instanceof Error && /distribution '[^']+' is not (found|supported)/.test(error.message)
      if (!missing) throw error
    }
  }
  return chromium.launch()
}

/**
 * A render's PNG, checked to be 8-bit, `size` pixels square and RGBA, or RGB
 * where `opaque`. An ICO or ICNS entry of another kind packs without complaint
 * and then shows as a blank square on the taskbar, and an iPhone icon may have
 * no alpha channel.
 */
function checkedPng(png, size, opaque) {
  const ok =
    png.toString('ascii', 12, 16) === 'IHDR' &&
    png.readUInt32BE(16) === size &&
    png.readUInt32BE(20) === size &&
    png[24] === 8 &&
    png[25] === (opaque ? 2 : 6)
  if (!ok) throw new Error(`the ${String(size)}px render is not an 8-bit ${opaque ? 'RGB' : 'RGBA'} PNG of that size`)
  return png
}

/* global document, Image, OffscreenCanvas -- drawIcon runs in the page */

/**
 * Runs in the page: draws `source` over `art` pixels of a `size` canvas, `at`
 * in from its edges, its corners rounded by `corner` of the art. It is drawn
 * several times as large and averaged down, because Chrome's own edges are too
 * coarse for an icon 16 pixels across.
 */
async function drawIcon({ source, size, at, corner }) {
  const scale = Math.min(16, Math.floor(4096 / size))
  const large = size * scale
  const image = new Image()
  image.src = source
  await image.decode()
  const drawn = new OffscreenCanvas(large, large).getContext('2d')
  const inset = at * scale
  const side = large - 2 * inset
  drawn.beginPath()
  drawn.roundRect(inset, inset, side, side, side * corner)
  if (corner > 0) drawn.clip()
  drawn.drawImage(image, inset, inset, side, side)
  const from = drawn.getImageData(0, 0, large, large).data

  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = size
  const to = canvas.getContext('2d')
  const pixels = to.createImageData(size, size)
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const sum = [0, 0, 0, 0]
      for (let v = 0; v < scale; v++) {
        for (let h = 0; h < scale; h++) {
          const i = ((y * scale + v) * large + x * scale + h) * 4
          const alpha = from[i + 3]
          for (let c = 0; c < 3; c++) sum[c] += from[i + c] * alpha
          sum[3] += alpha
        }
      }
      if (sum[3] === 0) continue
      const i = (y * size + x) * 4
      for (let c = 0; c < 3; c++) pixels.data[i + c] = sum[c] / sum[3]
      pixels.data[i + 3] = sum[3] / (scale * scale)
    }
  }
  to.putImageData(pixels, 0, 0)
  return canvas.toDataURL('image/png').split(',')[1]
}

// ---------------------------------------------------------------------------
// ICO: a 6-byte header, a 16-byte entry per image, then the payloads.
// Entries carry PNG rather than BMP, which every Windows since Vista reads.
// ---------------------------------------------------------------------------

function buildIco(entries) {
  const header = Buffer.alloc(6)
  header.writeUInt16LE(0, 0)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(entries.length, 4)

  const dir = Buffer.alloc(16 * entries.length)
  let offset = 6 + 16 * entries.length
  entries.forEach(({ size, png }, i) => {
    const at = i * 16
    // 256 is written as 0: the field is one byte and 256 does not fit in it.
    dir.writeUInt8(size >= 256 ? 0 : size, at)
    dir.writeUInt8(size >= 256 ? 0 : size, at + 1)
    dir.writeUInt8(0, at + 2)
    dir.writeUInt8(0, at + 3)
    dir.writeUInt16LE(1, at + 4)
    dir.writeUInt16LE(32, at + 6)
    dir.writeUInt32LE(png.length, at + 8)
    dir.writeUInt32LE(offset, at + 12)
    offset += png.length
  })

  return Buffer.concat([header, dir, ...entries.map((e) => e.png)])
}

// ---------------------------------------------------------------------------
// ICNS: the magic `icns` and the file's length, then one element per image -
// a four-character type, the element's length including its 8-byte header, and
// a PNG. Every type below takes PNG data on the macOS versions Electron runs on.
// ---------------------------------------------------------------------------

/**
 * The iconset `iconutil` would build: each point size at 1x and 2x, as
 * [type, pixels]. The pixel size is what the PNG must be; two types can share
 * one (a 16pt@2x image is a 32px image).
 */
const ICNS_TYPES = [
  ['icp4', 16],
  ['ic11', 32],
  ['icp5', 32],
  ['ic12', 64],
  ['ic07', 128],
  ['ic13', 256],
  ['ic08', 256],
  ['ic14', 512],
  ['ic09', 512],
  ['ic10', 1024]
]

/**
 * The pixel sizes whose art fills the canvas: they appear only in Finder's list
 * and sidebar, where every icon is drawn full, and the inset would leave the
 * dragon 13 and 26px across.
 */
const ICNS_FULL = new Set([16, 32])

function buildIcns(pngBySize) {
  const elements = ICNS_TYPES.map(([type, size]) => {
    const png = pngBySize.get(size)
    if (png === undefined) throw new Error(`no ${String(size)}px image for icns type ${type}`)
    const header = Buffer.alloc(8)
    header.write(type, 0, 'ascii')
    header.writeUInt32BE(8 + png.length, 4)
    return Buffer.concat([header, png])
  })
  const header = Buffer.alloc(8)
  header.write('icns', 0, 'ascii')
  header.writeUInt32BE(8 + elements.reduce((sum, e) => sum + e.length, 0), 4)
  return Buffer.concat([header, ...elements])
}

const browser = await launch()
try {
  const tab = await (await browser.newContext({ deviceScaleFactor: 1 })).newPage()
  const mark = readFileSync(join(BRAND, 'mark-colour.svg'), 'utf8')

  /**
   * `svg` rendered `size` pixels square, its art about `fill` of that and
   * centred. The inset is a whole number of pixels, so a straight edge is not
   * smeared across half of one.
   */
  async function render(svg, size, { fill = 1, corner = 0, opaque = false } = {}) {
    const at = Math.round((size * (1 - fill)) / 2)
    const png = await tab.evaluate(drawIcon, { source: dataUrl(svg), size, at, corner })
    if (!opaque) return checkedPng(Buffer.from(png, 'base64'), size, false)
    // A canvas always writes an alpha channel; a screenshot of a page that is covered has none.
    await tab.setViewportSize({ width: size, height: size })
    await tab.setContent(page(`<img src="data:image/png;base64,${png}">`))
    return checkedPng(await tab.screenshot(), size, true)
  }

  writeFileSync(join(BRAND, 'icon-dragon.svg'), squareIcon(mark))
  writeFileSync(join(BRAND, 'icon-dragon-circle.svg'), circleIcon(mark))

  const entries = []
  for (const size of SIZES) {
    const png = await render(circleIcon(mark, isSmall(size) ? SMALL_WINDOW : undefined), size)
    writeFileSync(join(BUILD, `icon-${String(size)}.png`), png)
    process.stdout.write(`  ${String(size).padStart(3)}px  ${String(png.length).padStart(6)} bytes\n`)
    entries.push({ size, png })
  }

  writeFileSync(join(BUILD, 'icon.ico'), buildIco(entries))
  // electron-builder's Linux target and the runtime window icon both want a PNG.
  writeFileSync(join(BUILD, 'icon.png'), entries[entries.length - 1].png)
  process.stdout.write(`icon.ico written with ${String(entries.length)} sizes\n`)

  const macPngs = new Map()
  for (const [, size] of ICNS_TYPES) {
    if (macPngs.has(size)) continue
    const art = squareIcon(mark, isSmall(size) ? SMALL_WINDOW : undefined)
    macPngs.set(size, await render(art, size, { fill: ICNS_FULL.has(size) ? 1 : MAC_FILL, corner: MAC_CORNER }))
  }
  writeFileSync(join(BUILD, 'icon.icns'), buildIcns(macPngs))
  process.stdout.write(`icon.icns written with ${String(ICNS_TYPES.length)} images\n`)

  const phone = {
    // iPhone: the whole square, which iOS rounds itself.
    'icon.png': await render(squareIcon(mark), PHONE_SIZE, { opaque: true }),
    // Android: the dragon over the ground `app.json` names, and alone for a themed icon.
    'icon-foreground.png': await render(bareDragon(mark, ANDROID_WINDOW), PHONE_SIZE),
    'icon-monochrome.png': await render(bareDragon(mark, ANDROID_WINDOW, true), PHONE_SIZE),
    // On the dark splash its disc is the ground itself, so one picture serves both.
    'splash.png': await render(circleIcon(mark), PHONE_SIZE)
  }
  for (const [name, png] of Object.entries(phone)) writeFileSync(join(MOBILE, name), png)
  process.stdout.write(`${Object.keys(phone).join(', ')} written for the phone\n`)

  // Not shipped: the sizes that actually get looked at, at their real size and
  // magnified nearest neighbour, on Windows 11's dark and light taskbars. Every
  // scale is a whole number, so each pixel stays square.
  const shown = [16, 24, 32, 48]
  const cell = 48 * 8
  const pad = 12
  const width = shown.length * cell + (shown.length + 1) * pad
  const height = 2 * (cell + 48 + 3 * pad)
  const images = (side) =>
    shown
      .map((size) => {
        const png = entries.find((e) => e.size === size).png
        return `<div style="width:${String(cell)}px"><img src="data:image/png;base64,${png.toString('base64')}" width="${String(side(size))}" style="image-rendering:pixelated"></div>`
      })
      .join('')
  const row = (ground) =>
    `<div style="display:flex;flex-wrap:wrap;align-items:end;gap:${String(pad)}px;padding:${String(pad)}px;background:${ground}">${images((size) => size)}${images(() => cell)}</div>`
  await tab.setViewportSize({ width, height })
  await tab.setContent(page(row('#202020') + row('#f3f3f3')))
  writeFileSync(join(BUILD, 'preview.png'), await tab.screenshot({ clip: { x: 0, y: 0, width, height } }))
  process.stdout.write('preview.png written\n')
} finally {
  await browser.close()
}
