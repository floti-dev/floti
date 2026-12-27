import { expect, it } from 'vitest'
import { EMPTY_ARRANGEMENT, openPanel, paneId, panelsOf } from '@floti/core/types'
import { retitled } from './pluginPanels'

it('renames the page that said so, in front or behind another, and nothing else', () => {
  const [board, inbox] = ['board', 'inbox'].map((tab) => ({ kind: 'plugin', plugin: 'notes', tab, params: {}, title: null }) as const) as [never, never]
  const both = openPanel(openPanel(EMPTY_ARRANGEMENT, board, { keep: true, strip: true }), inbox, { strip: true })
  const named = retitled(retitled(both, paneId(board), 'Plans'), paneId(inbox), 'Mail')
  expect(panelsOf(named)).toMatchObject([{ title: 'Plans' }, { title: 'Mail' }])
  expect(retitled(both, 'nobody', 'X')).toBe(both)
})
