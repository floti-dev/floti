import type { ContextMenuParams, WebContents } from 'electron'
import type { TextCommand, TextMenuAct, TextMenuAsk } from '../shared/textMenu'

/**
 * The right click on text in Floti's own pages, whose menu the window draws
 * (`TextMenu.tsx`). Chromium knows what is misspelled and which commands
 * apply, and tells only main. It raises `context-menu` for a click the page
 * left alone, so a row with a menu of its own never gets here.
 *
 * The word is the user's text: it goes to the window and is never logged. A
 * password field has none.
 */

const COMMANDS: readonly (readonly [TextCommand, 'canCut' | 'canCopy' | 'canPaste' | 'canSelectAll'])[] = [
  ['cut', 'canCut'],
  ['copy', 'canCopy'],
  ['paste', 'canPaste'],
  ['selectAll', 'canSelectAll']
]

/** What there is to do with the text under a right click, or null where there is no text to do it with. */
export function textMenuOf(
  params: Pick<ContextMenuParams, 'isEditable' | 'selectionText' | 'misspelledWord' | 'dictionarySuggestions' | 'editFlags' | 'formControlType'>
): TextMenuAsk | null {
  const { isEditable, selectionText, misspelledWord, dictionarySuggestions, editFlags, formControlType } = params
  if (!isEditable) {
    return selectionText.trim() !== '' && editFlags.canCopy ? { misspelled: null, suggestions: [], commands: ['copy'] } : null
  }
  const misspelled = misspelledWord === '' || formControlType === 'input-password' ? null : misspelledWord
  return {
    misspelled,
    suggestions: misspelled === null ? [] : [...new Set(dictionarySuggestions)],
    commands: COMMANDS.flatMap(([command, flag]) => (editFlags[flag] ? [command] : []))
  }
}

/** Tells `ask` of each right click on text in the page itself. What a frame in it holds is an artifact's or a plugin's. */
export function followTextMenu(contents: Pick<WebContents, 'on'>, ask: (menu: TextMenuAsk) => void): void {
  contents.on('context-menu', (_event, params) => {
    if (params.frame === null || params.frame.parent !== null) return
    const menu = textMenuOf(params)
    if (menu !== null) ask(menu)
  })
}

/** Does what was chosen, as Chromium's own editing, in the field that has the keyboard. */
export function actOnText(
  contents: Pick<WebContents, TextCommand | 'replaceMisspelling'> & { session: Pick<Electron.Session, 'addWordToSpellCheckerDictionary'> },
  act: TextMenuAct
): void {
  switch (act.do) {
    case 'replace':
      return contents.replaceMisspelling(act.word)
    case 'learn':
      contents.session.addWordToSpellCheckerDictionary(act.word)
      return
    default:
      return contents[act.do]()
  }
}
