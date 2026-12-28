import { GROUP_NAME_MAX } from '@floti/ui'

/** What Floti calls a group of sessions put together: their names, as they are called then, cut to what a host takes. */
export function nameOfTogether(names: readonly string[]): string {
  const name = names.map((each) => each.replace(/\s+/g, ' ').trim()).filter((each) => each !== '').join(', ')
  const letters = [...name]
  return letters.length <= GROUP_NAME_MAX ? name || 'Group' : `${letters.slice(0, GROUP_NAME_MAX - 1).join('').trimEnd()}…`
}

/**
 * Whether a group still has the name Floti gave it: that of two of these
 * sessions, or of all those in the group. A session called something else since
 * makes it a name of the person's, as nothing says otherwise.
 */
export function isNamedByFloti(name: string, inGroup: readonly string[], sessions: readonly string[]): boolean {
  if (inGroup.length > 1 && nameOfTogether(inGroup) === name) return true
  return sessions.some((first, at) => sessions.some((second, other) => at !== other && nameOfTogether([first, second]) === name))
}
