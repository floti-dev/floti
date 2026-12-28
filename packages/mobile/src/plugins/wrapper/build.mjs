/**
 * Writes `../runtime.generated.ts`: the wrapper page, what tells a drag of a
 * page's own from one between pages (`sideways.ts`), and the bridge and
 * primitives every plugin page is given, which are the desktop's own
 * (`packages/desktop/src/renderer/plugin-runtime`). They are part of the app,
 * so a page opens with no connection. Run it after a change to any of them:
 * `node src/plugins/wrapper/build.mjs`. A test fails while they differ.
 */
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { build as bundle } from 'rolldown'

const DESKTOP = new URL('../../../../desktop/src/renderer/plugin-runtime/', import.meta.url)

export const OUTPUT = new URL('../runtime.generated.ts', import.meta.url)

async function script(url) {
  const { output } = await bundle({
    input: fileURLToPath(url),
    platform: 'browser',
    // Paths in comments would name the folder it was built in.
    output: { format: 'iife', minify: true, comments: false },
    write: false,
    logLevel: 'warn'
  })
  return output[0].code.trimEnd()
}

export async function build() {
  const wrapper = await script(new URL('entry.ts', import.meta.url))
  if (/<\/script|<!--/i.test(wrapper)) throw new Error('The wrapper would end its own element')
  const hash = createHash('sha256').update(wrapper).digest('base64')
  const head = [
    '<meta name="viewport" content="width=device-width, initial-scale=1, interactive-widget=resizes-content">',
    '<style>html,body{height:100%;margin:0;overflow:hidden;background:transparent}iframe{display:block;width:100%;height:100%;border:0}</style>'
  ].join('')
  const html = [
    '<!doctype html><html><head><meta charset="utf-8">',
    // Which origin it may frame is a header, which the app sets for each page.
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'sha256-${hash}'; style-src 'unsafe-inline'; frame-src https:; base-uri 'none'; form-action 'none'">`,
    `${head}</head><body><script>${wrapper}</script></body></html>`
  ].join('')
  const css = readFileSync(new URL('floti.css', DESKTOP), 'utf8').replaceAll('\r\n', '\n')
  const bridge = await script(new URL('bridge-entry.ts', DESKTOP))
  const sideways = await script(new URL('sideways-entry.ts', import.meta.url))
  const text = (value) => JSON.stringify(value).replaceAll('\u2028', '\\u2028').replaceAll('\u2029', '\\u2029')
  return [
    '// Made by `wrapper/build.mjs`. Not edited by hand.',
    `export const WRAPPER = ${text(html)}`,
    // An iPhone runs the wrapper beside the page, not in it (`modules/plugin-page/ios`).
    `export const WRAPPER_PAGE = ${text(`<!doctype html><html><head><meta charset="utf-8">${head}</head><body></body></html>`)}`,
    `export const WRAPPER_SCRIPT = ${text(wrapper)}`,
    `export const SIDEWAYS = ${text(sideways)}`,
    `export const BRIDGE = ${text(bridge)}`,
    `export const PRIMITIVES = ${text(css)}`,
    ''
  ].join('\n')
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) writeFileSync(OUTPUT, await build())
