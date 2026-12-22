/**
 * Writes `../page.generated.ts`: the terminal's page with xterm in it, whole,
 * so it is part of the app and fetches nothing. Run it after a change here or
 * to xterm's version: `node src/session/terminal/page/build.mjs`. A test fails
 * while the two differ.
 */
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'

const { resolve } = createRequire(import.meta.url)
const text = (url) => readFileSync(url, 'utf8').replaceAll('\r\n', '\n')
const own = (name) => text(new URL(name, import.meta.url))
// A source map's address would be asked for.
const xterm = (path) => text(resolve(`@xterm/${path}`)).replace(/\n\/\/# sourceMappingURL=.*\s*$/, '\n')

export const OUTPUT = new URL('../page.generated.ts', import.meta.url)

export function build() {
  const scripts = [xterm('xterm/lib/xterm.js'), xterm('addon-unicode11/lib/addon-unicode11.js'), `${own('place.js').replaceAll(/^export /gm, '')}${own('page.js')}`]
  if (scripts.some((script) => /<\/script|<!--/i.test(script))) throw new Error('A script would end its own element')
  const hashes = scripts.map((script) => `'sha256-${createHash('sha256').update(script).digest('base64')}'`)
  const html = [
    '<!doctype html><html><head><meta charset="utf-8">',
    // Nothing is fetched and nothing else runs. xterm styles its rows as it draws them.
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src ${hashes.join(' ')}; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">`,
    '<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no">',
    `<style>${xterm('xterm/css/xterm.css')}\n${own('page.css')}</style></head>`,
    '<body><div id="view"><div id="sheet"></div></div><div id="touch"></div>',
    ...scripts.map((script) => `<script>${script}</script>`),
    '</body></html>'
  ].join('')
  return [
    '// Made by `page/build.mjs` from the files beside it and xterm.js. Not edited by hand.',
    '// xterm.js: Copyright (c) 2017-2019, The xterm.js authors; 2014-2016, SourceLair Private Company;',
    '// 2012-2013, Christopher Jeffrey. MIT License.',
    `export const PAGE = ${JSON.stringify(html).replaceAll('\u2028', '\\u2028').replaceAll('\u2029', '\\u2029')}`,
    ''
  ].join('\n')
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) writeFileSync(OUTPUT, build())
