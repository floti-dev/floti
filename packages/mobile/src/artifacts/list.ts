import { Cell } from '../runtime/store'
import type { KeptArtifact } from './artifacts'

export type Order = 'newest' | 'oldest' | 'title'

export const ORDERS: Readonly<Record<Order, string>> = { newest: 'Newest first', oldest: 'Oldest first', title: 'By title' }

/** The order the lists are in, for as long as the app runs. */
export const order = new Cell<Order>('newest')

const byTitle = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true })

/** The artifacts with every word of `typed` in what is known of them, in the order chosen. */
export function listOf(artifacts: readonly KeptArtifact[], typed: string, by: Order): readonly KeptArtifact[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean)
  const found = artifacts.filter(({ title, summary, sessionTitle }) => {
    const said = [title, summary, sessionTitle].join('\n').toLowerCase()
    return words.every((word) => said.includes(word))
  })
  return found.sort((a, b) => {
    if (by === 'title') return byTitle.compare(a.title, b.title)
    const later = Date.parse(b.updatedAt) - Date.parse(a.updatedAt)
    return by === 'newest' ? later : -later
  })
}

/** What the message box begins with when the user asks for changes: which artifact, for the agent, and room for the rest. */
export function changeOf({ id, title }: Pick<KeptArtifact, 'id' | 'title'>): string {
  return `Change the artifact “${title}” (${id}): `
}

/** `draft` with what the user began to ask after it, once. */
export function draftWith(draft: string, change: string): string {
  if (draft.includes(change.trim())) return draft
  return draft.trim() === '' ? change : `${draft.trimEnd()}\n\n${change}`
}
