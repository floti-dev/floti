import type { SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** The most of a command that a session's row has room for. */
const MOST_LETTERS = 200
const MOST_LINES = 4

/**
 * The command a session asks to run, where its row can show all of it and have
 * it answered. Null for anything longer, and for an edit or another tool's
 * call: those are answered in the session, where what they do can be read.
 */
export function commandInRow(prompt: SessionPrompt | undefined): string | null {
  if (prompt?.action !== 'run' || !prompt.answers.includes('allowOnce')) return null
  const { text } = prompt
  if (text.trim() === '' || text.length > MOST_LETTERS || text.split(/\r\n|\r|\n/).length > MOST_LINES) return null
  return text
}
