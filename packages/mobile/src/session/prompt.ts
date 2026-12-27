import type { SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { filesOr } from '../../../core/src/chat/prompt'
import { folderName } from '../hosts/home'

export { answeredWhat, headingOf } from '../../../core/src/chat/prompt'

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
