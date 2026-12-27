import type { HostId } from '../runtime/types'

/** A page of the stack, as the navigation keeps it. */
interface Open {
  name: string
  params?: object
}

/**
 * How many pages go when a session ends from its menu, the last of `open`: the
 * menu, and the session's own page where that is what is under it.
 */
export function pagesOfEnded(open: readonly Open[], hostId: HostId, sessionId: number): number {
  return pagesOf(open, 'Session', { hostId, sessionId })
}

/** The same for a plain terminal that is closed from its menu. */
export function pagesOfClosed(open: readonly Open[], hostId: HostId, terminalId: number): number {
  return pagesOf(open, 'Terminal', { hostId, terminalId })
}

function pagesOf(open: readonly Open[], name: string, of: Readonly<Record<string, unknown>>): number {
  const under = open.at(-2)
  const params: Readonly<Record<string, unknown>> = { ...under?.params }
  return under?.name === name && Object.entries(of).every(([key, value]) => params[key] === value) ? 2 : 1
}

/** The group whose pages are under a sheet, the last of `open`, if they are a group's. */
export function groupUnder(open: readonly Open[], hostId: HostId): string | undefined {
  const under = open.at(-2)
  const params: { readonly hostId?: unknown; readonly group?: unknown } = { ...under?.params }
  return under?.name === 'Session' && params.hostId === hostId && typeof params.group === 'string' ? params.group : undefined
}
