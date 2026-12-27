import { expect, it, vi } from 'vitest'
import { pluginPageId, type PluginPagesRef } from '@floti/core/types'
import type { PluginInfo } from '../../../../shared/ipc'
import { pluginPagesMenu } from './PluginPagesPane'

vi.mock('../bridge', () => import('../bridge.testkit'))

const plugin = { name: 'Trackr', tabs: { board: { title: 'Board' }, item: { title: 'Item' } } } as unknown as PluginInfo
const [board, item, gone] = [{ tab: 'board', params: {} }, { tab: 'item', params: { id: 'A-1' }, title: 'A-1' }, { tab: 'old', params: {} }].map((page) => ({ title: null, ...page })) as [PluginPagesRef['pages'][number], PluginPagesRef['pages'][number], PluginPagesRef['pages'][number]]
const idOf = (page: PluginPagesRef['pages'][number]): string => pluginPageId('trackr', page)
const menu = (pages: PluginPagesRef['pages'], preview: string | null = null) => {
  const did = { onShow: vi.fn(), onKeep: vi.fn(), onClose: vi.fn() }
  return { ...did, menu: pluginPagesMenu({ kind: 'plugin-pages', plugin: 'trackr', pages, active: idOf(item) }, plugin, { preview, ...did }) }
}
const rows = (from: ReturnType<typeof menu>): unknown[] => (from.menu?.entries ?? []).flatMap((entry) => (entry.kind === 'item' ? [[entry.label, entry.checked]] : []))

it('lists a plugin’s pages with the one in front checked, and leaves out one the plugin no longer has', () => {
  const shown = menu([board, item, gone])
  expect(rows(shown)).toEqual([['Board', false], ['A-1', true], ['Close page', undefined]])
  shown.menu?.onSelect(`page:${idOf(board)}`)
  expect(shown.onShow).toHaveBeenCalledExactlyOnceWith(idOf(board))
  shown.menu?.onSelect('close')
  expect(shown.onClose).toHaveBeenCalledExactlyOnceWith(idOf(item))
})

it('keeps the page the next would replace, and is no menu for one kept page', () => {
  const shown = menu([item], idOf(item))
  expect(rows(shown).map((row) => (row as unknown[])[0])).toEqual(['A-1', 'Keep page', 'Close page'])
  shown.menu?.onSelect('keep')
  expect(shown.onKeep).toHaveBeenCalledExactlyOnceWith(idOf(item))
  expect(menu([item]).menu).toBeUndefined()
})
