import type { NoteLink } from '../../../core/src/chat/noteLinks'
import { wholePath } from '../../../core/src/chat/paths'
import type { ResponseOf } from '../runtime/types'
import { parentOf } from './files'

/** What the host says of a note's links. */
export type HostLinks = ResponseOf<'content:render'>['links']

/**
 * The path `link` of the note at `note` leads to, or null for nothing there.
 * `links` is the host's one answer, null where there was none. An older host
 * answers for `[[links]]` alone: a path is then taken from the note's folder.
 */
export function pathOf(link: NoteLink, note: string, links: HostLinks | null): string | null {
  if (link.target === '') return note
  const answers = (links ?? []).filter(({ target }) => target === link.target)
  if (answers.length > 0) return answers.find(({ resolved }) => resolved !== null)?.resolved ?? null
  return link.isWiki ? null : wholePath(link.target, parentOf(note))
}
