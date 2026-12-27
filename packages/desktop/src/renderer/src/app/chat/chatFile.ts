import { within } from '@floti/core/chat'

/** `path` whole and in one spelling: from `folder` on where it is not absolute. */
export function wholePath(path: string, folder: string): string {
  const windows = /^([a-z]:|[\\/]{2})/i.test(folder)
  const separator = windows ? '\\' : '/'
  const isAbsolute = windows ? /^([a-z]:)?[\\/]/i.test(path) : path.startsWith('/')
  const drive = /^[a-z]:/i.exec(folder)?.[0] ?? ''
  const whole = !isAbsolute ? `${folder}${separator}${path}` : windows && /^[\\/](?![\\/])/.test(path) ? drive + path : path
  const [, start = '', rest = ''] = (windows ? /^([a-z]:[\\/]|[\\/]{2})?(.*)$/is : /^(\/)?(.*)$/s).exec(whole) ?? []
  const parts: string[] = []
  for (const part of rest.split(windows ? /[\\/]+/ : /\/+/)) {
    if (part === '..') parts.pop()
    else if (part !== '' && part !== '.') parts.push(part)
  }
  return (windows ? start.replaceAll('/', '\\') : start) + parts.join(separator)
}

/**
 * The file a session's chat names, and the folder its panel reads it from: the
 * session's own, or else the deepest its host knows that holds it. One in none
 * of them keeps the session's, and its panel says that it cannot be shown.
 */
export async function chatFile(named: string, folder: string, scopes: () => Promise<ReadonlyArray<{ path: string }>>): Promise<{ root: string; path: string }> {
  const path = wholePath(named, folder)
  const isIn = (root: string): boolean => within(path, root) !== path
  if (isIn(folder)) return { root: folder, path }
  const holding = (await scopes().catch(() => [])).filter(({ path: root }) => isIn(root)).sort((a, b) => b.path.length - a.path.length)
  return { root: holding[0]?.path ?? folder, path }
}
