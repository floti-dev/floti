/**
 * What a plugin's page is served, as the desktop's `main/plugins/protocol.ts`
 * serves it. The other headers are the WebView's own (`modules/plugin-page`),
 * on every answer.
 */
import type { FlotiTheme } from './theme'

export interface Served {
  readonly status: number
  readonly contentType: string
  readonly body: Uint8Array
}

/** What a plugin's page may do: the desktop's policy, word for word. */
export const PLUGIN_HEADERS = {
  'Content-Security-Policy': [
    "default-src 'none'",
    "script-src 'self'",
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob:",
    "font-src 'self' data:",
    "media-src 'self' blob:",
    "worker-src 'self'",
    "connect-src 'none'",
    "frame-src 'none'",
    "object-src 'none'",
    "form-action 'none'",
    "base-uri 'none'"
  ].join('; ')
} as const

/** What the app gives every page, under `/__floti/`. */
export interface Runtime {
  readonly bridge: string
  readonly primitives: string
  readonly face: (name: FaceName) => Promise<Uint8Array>
}

/** The app's type, by the file each weight of it is served as. */
const FACES = {
  'geist-400.ttf': { family: 'Geist', weight: 400 },
  'geist-500.ttf': { family: 'Geist', weight: 500 },
  'geist-600.ttf': { family: 'Geist', weight: 600 },
  'geist-mono-400.ttf': { family: 'Geist Mono', weight: 400 },
  'geist-mono-500.ttf': { family: 'Geist Mono', weight: 500 }
} as const

export type FaceName = keyof typeof FACES

const isFace = (name: string): name is FaceName => Object.hasOwn(FACES, name)

/**
 * After the primitives and in their layer: a page that names no font of its own
 * is set in the app's, and one that does keeps it.
 */
const TYPE = `
${Object.entries(FACES)
  .map(
    ([file, { family, weight }]) =>
      `@font-face { font-family: '${family}'; font-weight: ${weight}; font-display: block; src: url('/__floti/${file}') format('truetype'); }`
  )
  .join('\n')}
@layer floti {
  :root {
    --floti-font-sans: 'Geist', system-ui, sans-serif;
    --floti-font-mono: 'Geist Mono', ui-monospace, monospace;
  }
}
`

const RUNTIME = '/__floti/'

/** The desktop's list (`main/content.ts`), for what a page is made of. */
const TYPES: Readonly<Record<string, string>> = {
  html: 'text/html; charset=utf-8',
  htm: 'text/html; charset=utf-8',
  js: 'text/javascript; charset=utf-8',
  mjs: 'text/javascript; charset=utf-8',
  css: 'text/css; charset=utf-8',
  json: 'application/json; charset=utf-8',
  svg: 'image/svg+xml',
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  avif: 'image/avif',
  ico: 'image/x-icon',
  woff: 'font/woff',
  woff2: 'font/woff2',
  txt: 'text/plain; charset=utf-8',
  md: 'text/plain; charset=utf-8'
}

export function refusal(status: number, why: string): Served {
  return { status, contentType: 'text/plain; charset=utf-8', body: new TextEncoder().encode(why) }
}

/** The path a request names, as the host takes one, or null for one that names nothing. */
export function fileOf(encoded: string): string | null {
  try {
    const path = encoded.split('/').filter(Boolean).map(decodeURIComponent).join('/')
    return path === '' || path.includes('\0') ? null : path
  } catch {
    return null
  }
}

export const isDocument = (path: string): boolean => /\.html?$/i.test(path)

/** Answers what a page asked its origin for. `read` is where its plugin's own files come from. */
export async function serve(
  asked: string,
  runtime: Runtime,
  theme: () => FlotiTheme,
  read: (path: string) => Promise<Served>
): Promise<Served> {
  const text = new TextEncoder()
  if (asked.startsWith(RUNTIME)) {
    const name = asked.slice(RUNTIME.length)
    if (name === 'bridge.js') return { status: 200, contentType: TYPES['js'] ?? '', body: text.encode(runtime.bridge) }
    if (name === 'floti.css') return { status: 200, contentType: TYPES['css'] ?? '', body: text.encode(runtime.primitives + TYPE) }
    if (isFace(name)) return { status: 200, contentType: 'font/ttf', body: await runtime.face(name) }
    return refusal(404, 'Not found')
  }
  const path = fileOf(asked)
  if (path === null) return refusal(404, 'Not found')
  const file = await read(path)
  if (file.status !== 200) return file
  const contentType = TYPES[/\.([^./]+)$/.exec(path)?.[1]?.toLowerCase() ?? ''] ?? file.contentType
  if (!isDocument(path)) return { status: 200, contentType, body: file.body }
  const boot = JSON.stringify({ theme: theme(), channels: 'host', onHostComputer: false })
  return { status: 200, contentType, body: text.encode(withRuntime(new TextDecoder().decode(file.body), boot)) }
}

/**
 * The page with the runtime's two tags at the top of its `<head>`, so the
 * bridge is there before the plugin's first line runs. It is told that it is
 * under a finger, and is as wide as the phone unless it says itself. A tag
 * that would have the browser look up the names it links to is taken out.
 */
export function withRuntime(given: string, boot: string): string {
  const html = given.replace(/<meta\s[^>]*x-dns-prefetch-control[^>]*>/gi, '')
  const attribute = boot.replace(/&/g, '&amp;').replace(/'/g, '&#39;').replace(/</g, '&lt;')
  const viewport = /<meta\s[^>]*name\s*=\s*["']?viewport\b/i.test(html)
    ? ''
    : '<meta name="viewport" content="width=device-width, viewport-fit=cover">'
  const tags =
    `${viewport}<link rel="stylesheet" href="${RUNTIME}floti.css">` +
    `<script src="${RUNTIME}bridge.js" data-floti-boot='${attribute}'></script>`
  const root = /<html(?=[\s>])/i.exec(html)
  const doctype = /^\s*<!doctype[^>]*>/i.exec(html)
  const touch = root
    ? insert(html, root.index + root[0].length, ' data-touch')
    : insert(html, doctype?.[0].length ?? 0, '<html data-touch>')
  const head = /<head(?:\s[^>]*)?>/i.exec(touch) ?? /<html\s[^>]*>/i.exec(touch)
  return head ? insert(touch, head.index + head[0].length, tags) : tags + touch
}

const insert = (text: string, at: number, what: string) => text.slice(0, at) + what + text.slice(at)
