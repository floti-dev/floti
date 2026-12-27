import { expect, it } from 'vitest'
import { closePluginPage, EMPTY_ARRANGEMENT, focusedPanel, openPanel, paneId, panelsOf, pluginPageId, sessionRef, type PluginPage, type PluginPagesRef } from '@floti/core/types'
import { changePages, openInStrip, pagesPanel, retitled } from './pluginPanels'

const page = (tab: string): PluginPage => ({ tab, params: {}, title: null })
const strip: PluginPagesRef = { kind: 'plugin-pages', plugin: 'notes', pages: [page('home')], active: null }
const window = openPanel(openPanel(EMPTY_ARRANGEMENT, strip, { maker: null }), sessionRef(1), { maker: null })
const tabsIn = (from: typeof window): string[] => pagesPanel(from, 'notes')!.pages.map(({ tab }) => tab)

it('opens a page in the strip a plugin has here, in place of the last one opened unless that is kept', () => {
  const first = openInStrip(window, strip, page('one'), null, false)
  expect(tabsIn(first.arrangement)).toEqual(['home', 'one'])
  expect(focusedPanel(first.arrangement)?.kind).toBe('plugin-pages')
  const next = openInStrip(first.arrangement, pagesPanel(first.arrangement, 'notes')!, page('two'), first.preview, false)
  expect(tabsIn(next.arrangement)).toEqual(['home', 'two'])
})

it('closes the panel with the last page of its strip', () => {
  const closed = changePages(window, 'notes', (layout) => closePluginPage(layout, 'notes', pluginPageId('notes', page('home'))))
  expect(pagesPanel(closed, 'notes')).toBeUndefined()
  expect(changePages(window, 'other', () => { throw new Error('it has no strip') })).toBe(window)
})

it('renames a plugin’s own panel, or the page in its strip that said so, and nothing else', () => {
  const board = { kind: 'plugin', plugin: 'notes', tab: 'board', params: {}, title: null } as const
  const both = openPanel(window, board, { maker: null })
  const named = retitled(retitled(both, paneId(board), 'Plans'), pluginPageId('notes', page('home')), 'Inbox')
  expect(panelsOf(named).flatMap((ref) => (ref.kind === 'plugin' ? [ref.title] : ref.kind === 'plugin-pages' ? ref.pages.map(({ title }) => title) : []))).toEqual(
    expect.arrayContaining(['Plans', 'Inbox'])
  )
  expect(retitled(both, 'nobody', 'X')).toBe(both)
})
