/**
 * What a session waits on, in the app's words. The phone takes this file by
 * its path, so it imports nothing.
 */

/** The three things the host names a wait by, with their article; null for the agent's own words. */
export function waitsOnPhrase(text: string): string | null {
  switch (text) {
    case 'permission prompt':
      return 'a permission prompt'
    case 'question':
      return 'a question'
    case 'sign-in':
      return 'a sign-in'
    default:
      return null
  }
}

/** What a wait is on, as a line of its own: "Waiting on a question", or the agent's own words. */
export function waitsOnLine(text: string): string {
  const phrase = waitsOnPhrase(text)
  const line = phrase === null ? text.replace(/\.$/, '') : `waiting on ${phrase}`
  return `${line.charAt(0).toUpperCase()}${line.slice(1)}`
}
