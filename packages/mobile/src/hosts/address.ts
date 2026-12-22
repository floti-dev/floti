import type { HostAddress } from '../runtime/types'

export const SSH_PORT = 22

/** What the user typed as an SSH target, or what is wrong with it. */
export type ParsedTarget = { readonly address: HostAddress } | { readonly error: string }

/** Reads `user@name`, with a port after a colon when it is not 22. An IPv6 address is in brackets, as ssh takes one. */
export function parseTarget(text: string): ParsedTarget {
  const target = text.trim()
  if (/\s/.test(target)) return { error: 'An SSH target has no spaces.' }
  const at = target.lastIndexOf('@')
  const user = target.slice(0, Math.max(at, 0))
  if (user === '') return { error: 'Start with your user name on that computer, as in name@computer.' }
  const rest = target.slice(at + 1)
  const parts = /^(\[[^\]]+\]|[^:[\]]+)(?::(\d+))?$/.exec(rest)
  if (!parts?.[1]) return { error: 'After the @ goes the computer’s name or address, then a colon and a port if it has one.' }
  const port = parts[2] === undefined ? SSH_PORT : Number(parts[2])
  if (port < 1 || port > 65_535) return { error: 'A port is a number from 1 to 65535.' }
  return { address: { user, host: parts[1].replace(/^\[|\]$/g, ''), port } }
}

/** The address as `parseTarget` reads it. */
export function targetOf({ user, host, port }: HostAddress): string {
  const name = host.includes(':') ? `[${host}]` : host
  return `${user}@${name}${port === SSH_PORT ? '' : `:${port}`}`
}

/** What a host is called when the user gives it no name: the first part of its own. */
export function nameFrom({ host }: HostAddress): string {
  const numbers = /^[\d.]+$/.test(host) || host.includes(':')
  return numbers ? host : (host.split('.')[0] ?? host)
}

export function sameAddress(one: HostAddress, other: HostAddress): boolean {
  return one.user === other.user && one.port === other.port && one.host.toLowerCase() === other.host.toLowerCase()
}
