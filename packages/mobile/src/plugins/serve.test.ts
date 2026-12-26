import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { androidOrigin, iosOrigin, linkTo, pathOf, readLink } from './address'
import { refusal, serve, type Served, withRuntime } from './serve'
import { PHONE_THEME, themeBy } from '../theme/tokens'
import { pageTheme } from './theme'
import { build, OUTPUT } from './wrapper/build.mjs'

const text = ({ body }: Served) => new TextDecoder().decode(body)
const page = (contents: string, contentType = 'text/plain'): Served => ({
  status: 200,
  contentType,
  body: new TextEncoder().encode(contents)
})
const RUNTIME = { bridge: 'the bridge', primitives: 'the styles', face: async (name: string) => new TextEncoder().encode(name) }

function ask(path: string, files: Record<string, Served> = {}) {
  const read: string[] = []
  const answer = serve(path, RUNTIME, () => pageTheme(themeBy(PHONE_THEME)), async (file) => {
    read.push(file)
    return files[file] ?? refusal(404, 'Not found')
  })
  return answer.then((served) => ({ served, read }))
}

describe('what a page is served', () => {
  it("is the app's own bridge and styles, and nothing else under their folder", async () => {
    expect(text((await ask('/__floti/bridge.js')).served)).toBe('the bridge')
    expect(text((await ask('/__floti/floti.css')).served)).toMatch(/^the styles/)
    const { served, read } = await ask('/__floti/other.js')
    expect([served.status, read]).toEqual([404, []])
  })

  it("is the app's type, each file its styles name", async () => {
    const files = [...text((await ask('/__floti/floti.css')).served).matchAll(/url\('([^']+)'\)/g)].map(([, file]) => file ?? '')
    expect(files).toHaveLength(5)
    for (const file of files) {
      const { served, read } = await ask(file)
      expect([served.status, served.contentType, text(served), read]).toEqual([200, 'font/ttf', file.replace('/__floti/', ''), []])
    }
  })

  it("is the plugin's file, by its decoded path and its extension's type", async () => {
    const { served, read } = await ask('/panel/a%20b.JS', { 'panel/a b.JS': page('code') })
    expect(read).toEqual(['panel/a b.JS'])
    expect(served.contentType).toBe('text/javascript; charset=utf-8')
    expect((await ask('/a.bin', { 'a.bin': page('x', 'application/x-own') })).served.contentType).toBe('application/x-own')
  })

  it.each(['/', '//', '/a%00b', '/%zz'])('is nothing for %s', async (path) => {
    const { served, read } = await ask(path)
    expect([served.status, read]).toEqual([404, []])
  })

  it("is a host's refusal as it is", async () => {
    expect((await ask('/a.html', { 'a.html': refusal(503, 'Not connected') })).served).toEqual(refusal(503, 'Not connected'))
  })
})

describe("a page's runtime", () => {
  const boot = `{"a":"<b>&'"}`

  it('comes before anything of its own, and says it is under a finger', () => {
    const html = withRuntime('<!doctype html><html lang="en"><head><script src="a.js"></script></head></html>', boot)
    expect(html).toBe(
      '<!doctype html><html data-touch lang="en"><head>' +
        '<meta name="viewport" content="width=device-width, viewport-fit=cover">' +
        '<link rel="stylesheet" href="/__floti/floti.css">' +
        `<script src="/__floti/bridge.js" data-floti-boot='{"a":"&lt;b>&amp;&#39;"}'></script>` +
        '<script src="a.js"></script></head></html>'
    )
  })

  it('takes out a word of the page for looking names up ahead', () => {
    const html = withRuntime(`<head><meta http-equiv="X-DNS-Prefetch-Control" content="on"><META content=on http-equiv=x-dns-prefetch-control></head>`, boot)
    expect(html).not.toMatch(/dns-prefetch/i)
  })

  it('leaves a width of its own, and needs no head and no html', () => {
    expect(withRuntime('<html><head><meta name="viewport" content="x"></head></html>', boot)).not.toContain('viewport-fit')
    expect(withRuntime('<!doctype html><p>', boot)).toMatch(/^<!doctype html><html data-touch><meta .*<\/script><p>$/)
    expect(withRuntime('<html><header></header></html>', boot)).toMatch(/^<html data-touch><meta .*<\/script><header>/)
  })
})

describe('where a page is', () => {
  it('has an origin of its own for each plugin and host', () => {
    const origins = [androidOrigin('h1', 'a'), androidOrigin('h1', 'b'), androidOrigin('h2', 'a')]
    expect(origins).toEqual([
      'https://a.h1.floti-plugin.invalid',
      'https://b.h1.floti-plugin.invalid',
      'https://a.h2.floti-plugin.invalid'
    ])
    expect(iosOrigin('h1', 'a')).toBe('floti-plugin://a.h1')
    for (const [host, plugin] of [['h1', 'a.b'], ['h.1', 'a'], ['h1', 'a/'], ['', 'a']] as const) {
      expect(() => androidOrigin(host, plugin)).toThrow()
      expect(() => iosOrigin(host, plugin)).toThrow()
    }
  })

  it("is the host's address for it, of that plugin alone", () => {
    expect(pathOf('floti-plugin://tasks/a/b.html?c=d', 'tasks')).toBe('/a/b.html?c=d')
    expect(pathOf('floti-plugin://other/a.html', 'tasks')).toBeNull()
    expect(pathOf('https://tasks/a.html', 'tasks')).toBeNull()
  })

  it('is a link that names it and nothing more', () => {
    const at = { hostId: 'h1', plugin: 'tasks', surface: 'panel', name: 'main' } as const
    expect(readLink(linkTo(at))).toEqual(at)
    for (const link of [
      'floti://plugin/h1/tasks/panel',
      'floti://plugin/h1/tasks/background/main',
      'floti://plugin/h1/ta.sks/panel/main',
      'floti://plugin/h1/tasks/panel/main?a=b',
      'floti://plugin/h1/tasks/panel/main/more',
      'https://plugin/h1/tasks/panel/main'
    ]) {
      expect(readLink(link)).toBeNull()
    }
  })
})

describe("the desktop's own", () => {
  const read = (path: string) => readFileSync(fileURLToPath(new URL(`../../../${path}`, import.meta.url)), 'utf8')
  /** The parts of the string or list that begins at `from`, as one. */
  const literals = (source: string, from: string, to: string) => {
    const start = source.indexOf(from)
    const said = source.slice(start, source.indexOf(to, start))
    return [...said.matchAll(/"([^"]+)"/g)].map(([, part]) => part).join('')
  }

  it.each([
    ['android', 'android/src/main/java/dev/floti/pluginpage/Sealed.kt', 'PLUGIN_CSP ='],
    ['ios', 'ios/Sealed.swift', 'let pluginPolicy =']
  ])('content policy is the one a page has on %s', (_, file, from) => {
    const here = literals(read(`mobile/modules/plugin-page/${file}`).replaceAll('\r\n', '\n'), from, '\n\n')
    const desktop = read('desktop/src/main/plugins/protocol.ts')
    const start = desktop.indexOf('PLUGIN_CSP')
    const theirs = desktop.slice(start, desktop.indexOf("join('; ')", start))
    const directives = [...theirs.matchAll(/["`]([^"`]+)["`]/g)].map(([, part]) => part)
    expect(directives.length).toBeGreaterThan(8)
    expect(here.split(/;\s*/).sort()).toEqual(directives.sort())
  })

  it('messages are the ones the wrapper takes', () => {
    const wire = read('desktop/src/renderer/plugin-runtime/wire.ts')
    const wrapper = read('mobile/src/plugins/wrapper/wrapper.ts')
    for (const name of ['HELLO', 'CONNECT', 'CONTEXT_PREFIX']) {
      const line = new RegExp(`export const ${name} = '([^']+)'`)
      expect(line.exec(wrapper)?.[1]).toBe(line.exec(wire)?.[1])
      expect(line.exec(wire)).not.toBeNull()
    }
  })

  // Made again with `node src/plugins/wrapper/build.mjs`.
  it('bridge and styles, and the wrapper, are the ones the app holds', async () => {
    expect((await build()).replaceAll('\r\n', '\n')).toBe(readFileSync(OUTPUT, 'utf8').replaceAll('\r\n', '\n'))
  })
})
