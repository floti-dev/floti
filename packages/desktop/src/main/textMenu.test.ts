import { EventEmitter } from 'node:events'
import { expect, it, vi } from 'vitest'
import type { WebContents } from 'electron'
import type { TextMenuAsk } from '../shared/textMenu'
import { actOnText, followTextMenu, textMenuOf } from './textMenu'

type Params = Parameters<typeof textMenuOf>[0]

const NONE = { canUndo: false, canRedo: false, canCut: false, canCopy: false, canPaste: false, canDelete: false, canSelectAll: false, canEditRichly: false }

const inField = (patch: Partial<Params> = {}): Params => ({
  isEditable: true,
  selectionText: '',
  misspelledWord: '',
  dictionarySuggestions: [],
  editFlags: { ...NONE, canPaste: true, canSelectAll: true },
  formControlType: 'text-area',
  ...patch
})

it('offers each suggestion once for a misspelled word, and the commands that apply', () => {
  expect(textMenuOf(inField({ misspelledWord: 'mesage', dictionarySuggestions: ['message', 'massage', 'message'] }))).toEqual({
    misspelled: 'mesage',
    suggestions: ['message', 'massage'],
    commands: ['paste', 'selectAll']
  })
})

it('offers cut and copy with something selected in a field', () => {
  expect(textMenuOf(inField({ editFlags: { ...NONE, canCut: true, canCopy: true, canPaste: true, canSelectAll: true } }))?.commands).toEqual([
    'cut',
    'copy',
    'paste',
    'selectAll'
  ])
})

it('says no word of a password field', () => {
  expect(textMenuOf(inField({ formControlType: 'input-password', misspelledWord: 'hunterr', dictionarySuggestions: ['hunter'] }))).toEqual({
    misspelled: null,
    suggestions: [],
    commands: ['paste', 'selectAll']
  })
})

it('offers only Copy on selected text outside a field, and nothing where none is selected', () => {
  const editFlags = { ...NONE, canCopy: true, canSelectAll: true }
  expect(textMenuOf(inField({ isEditable: false, selectionText: 'some words', editFlags }))).toEqual({ misspelled: null, suggestions: [], commands: ['copy'] })
  expect(textMenuOf(inField({ isEditable: false, selectionText: ' \n', editFlags }))).toBeNull()
})

it('hears the page itself and none of the frames in it', () => {
  const contents = new EventEmitter()
  const asked: TextMenuAsk[] = []
  followTextMenu(contents as unknown as WebContents, (menu) => asked.push(menu))
  contents.emit('context-menu', {}, { ...inField(), frame: { parent: {} } })
  contents.emit('context-menu', {}, { ...inField(), frame: null })
  expect(asked).toEqual([])
  contents.emit('context-menu', {}, { ...inField(), frame: { parent: null } })
  expect(asked).toHaveLength(1)
})

it('leaves the editing to Chromium', () => {
  const learn = vi.fn(() => true)
  const contents = { cut: vi.fn(), copy: vi.fn(), paste: vi.fn(), selectAll: vi.fn(), replaceMisspelling: vi.fn(), session: { addWordToSpellCheckerDictionary: learn } }
  actOnText(contents, { do: 'replace', word: 'message' })
  actOnText(contents, { do: 'learn', word: 'mesage' })
  for (const command of ['cut', 'copy', 'paste', 'selectAll'] as const) {
    actOnText(contents, { do: command })
    expect(contents[command]).toHaveBeenCalledOnce()
  }
  expect(contents.replaceMisspelling.mock.calls).toEqual([['message']])
  expect(learn.mock.calls).toEqual([['mesage']])
})
