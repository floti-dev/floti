import { GROUP_NAME_MAX } from '@floti/ui'

/** What Floti calls a group of sessions put together: their names, as they are called then, cut to what a host takes. */
export function nameOfTogether(names: readonly string[]): string {
  const name = names.map((each) => each.replace(/\s+/g, ' ').trim()).filter((each) => each !== '').join(', ')
  const letters = [...name]
  return letters.length <= GROUP_NAME_MAX ? name || 'Group' : `${letters.slice(0, GROUP_NAME_MAX - 1).join('').trimEnd()}…`
}

/** Whether `name` is what Floti calls some three or more of these sessions, in any order. */
function isNameOfSome(name: string, sessions: readonly string[]): boolean {
  const left = new Map<string, number>()
  for (const each of sessions.map((session) => nameOfTogether([session]))) left.set(each, (left.get(each) ?? 0) + 1)
  // A name that was cut says only how it began.
  const start = name.endsWith('…') ? name.slice(0, -1) : name
  const goesOn = (picked: readonly string[]): boolean => {
    if (picked.length > 2 && nameOfTogether(picked) === name) return true
    const said = picked.join(', ')
    if (said.length > start.length || !start.startsWith(said)) return false
    return [...left].some(([each, count]) => {
      const next = [...picked, each]
      const both = next.join(', ')
      if (count === 0 || !(start.startsWith(both) || both.startsWith(start))) return false
      left.set(each, count - 1)
      const is = goesOn(next)
      left.set(each, count)
      return is
    })
  }
  return goesOn([])
}

/**
 * Whether a group still has the name Floti gave it: that of all those in the
 * group, or of two or more of these sessions. A session called something else
 * since makes it a name of the person's, as nothing says otherwise.
 */
export function isNamedByFloti(name: string, inGroup: readonly string[], sessions: readonly string[]): boolean {
  if (inGroup.length > 1 && nameOfTogether(inGroup) === name) return true
  return sessions.some((first, at) => sessions.some((second, other) => at !== other && nameOfTogether([first, second]) === name)) || isNameOfSome(name, sessions)
}
