import type { ParkedDraft } from './useDocument'
import { desktop } from './bridge'

/**
 * Unsaved notes, by file, for as long as the window is open.
 *
 * A note's editor lives in its panel, and a panel is unmounted whenever another
 * arrangement or a page is shown - so the draft is kept here rather than
 * in the editor, and handed back when the panel is drawn again. Closing the panel
 * keeps it too: opening the file again brings the edits back, marked unsaved,
 * rather than losing them to a click on a cross.
 *
 * Not React state, deliberately. A draft changes on every keystroke and
 * nothing outside the panel draws it; the panel's unsaved dot is told
 * separately, once per change of dirty, not once per letter. Main is told
 * whether there is any, so that it does not quit over them for an update.
 */
const parked = new Map<string, ParkedDraft>()

export const drafts = {
  get(key: string): ParkedDraft | null {
    return parked.get(key) ?? null
  },
  /** Null forgets it - the draft was saved, reverted, or reloaded over. */
  set(key: string, draft: ParkedDraft | null): void {
    const had = parked.size > 0
    if (draft === null) parked.delete(key)
    else parked.set(key, draft)
    const has = parked.size > 0
    if (has !== had) desktop.send('window:unsaved', has)
  }
}
