import type { SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { within } from './diff'

/** Over a prompt's card. `agent` is what the session's program is called. */
export function headingOf({ action, tool, answers }: SessionPrompt, agent: string): string {
  if (action !== 'other') return `${agent} wants to ${action}`
  return answers.length > 0 ? `${agent} wants to use ${tool}` : `${agent} is asking in its own menu`
}

/** What was allowed or denied in a session that works in `folder`. */
export function answeredWhat({ action, tool, text, edits }: SessionPrompt, folder: string | null): string {
  if (action === 'edit') return `Edit ${filesOr(edits, within(text, folder))}`
  return text === '' ? tool : text.trim().replaceAll(/\s+/g, ' ')
}

/** How many files an edit is of, or `one` where it is a single one. */
export function filesOr(edits: SessionPrompt['edits'], one: string): string {
  return edits && edits.length > 1 ? `${edits.length} files` : one
}
