import type { SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { folderName } from '../hosts/home'
import { within } from './chat/diff'

/** What a session asks for, as a line in a list, or null for a prompt that is neither a command nor an edit. */
export function wantsLine({ action, text, edits }: SessionPrompt): string | null {
  switch (action) {
    case 'run':
      return `Wants to run ${text.trim().replaceAll(/\s+/g, ' ')}`
    case 'edit':
      return `Wants to edit ${filesOr(edits, folderName(text))}`
    case 'other':
      return null
  }
}

/** Over a prompt's card. `agent` is what the session's program is called. */
export function headingOf({ action, tool, answers }: SessionPrompt, agent: string): string {
  if (action !== 'other') return `${agent} wants to ${action}`
  return answers.length > 0 ? `${agent} wants to use ${tool}` : `${agent} is asking in its own menu`
}

/** What was allowed or denied in a session that works in `folder`, and whether it is machine data. */
export function answeredWhat(
  { action, tool, text, edits }: SessionPrompt,
  folder: string | null
): { text: string; mono: boolean } {
  if (action === 'edit') return { text: `Edit ${filesOr(edits, within(text, folder))}`, mono: false }
  return text === '' ? { text: tool, mono: false } : { text: text.trim().replaceAll(/\s+/g, ' '), mono: true }
}

/** How many files an edit is of, or `one` where it is a single one. */
function filesOr(edits: SessionPrompt['edits'], one: string): string {
  return edits && edits.length > 1 ? `${edits.length} files` : one
}
