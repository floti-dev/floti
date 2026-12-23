/**
 * The build number of an app made at `now`: the day, then the hour and minute,
 * in UTC. App Store Connect takes each number once for a version, and only a
 * higher one than the last.
 */
export function buildNumberAt(now) {
  const day = now.toISOString().slice(0, 10).replaceAll('-', '')
  return `${day}.${now.getUTCHours() * 100 + now.getUTCMinutes()}`
}

/** An Apple team's id as somebody typed or saved it, or null where it is none. */
export function teamIdOf(text) {
  const id = text.trim().toUpperCase()
  return /^[A-Z0-9]{10}$/.test(id) ? id : null
}
