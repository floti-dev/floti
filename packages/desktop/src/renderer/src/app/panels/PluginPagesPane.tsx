import type { JSX } from 'react'
import { frontPluginPage, pluginPageId, type PluginPagesRef } from '@floti/core/types'
import type { MenuEntry } from '@floti/ui'
import type { PluginInfo } from '../../../../shared/ipc'
import { PluginFrame } from '../PluginFrame'
import type { PanelView } from './PanelArea'

/** The pages of a plugin's panel whose tabs the plugin still declares. */
const declared = (ref: PluginPagesRef, plugin: PluginInfo): PluginPagesRef => ({
  ...ref,
  pages: ref.pages.filter((page) => plugin.tabs[page.tab] !== undefined)
})

export interface PluginPagesActs {
  /** The page the next one takes the place of, or null. */
  preview: string | null
  onShow: (page: string) => void
  onKeep: (page: string) => void
  onClose: (page: string) => void
}

const KEEP = 'keep'
const CLOSE = 'close'

/** The menu on the panel's name: its pages, and what is done with the one in front. None where there is only the one. */
export function pluginPagesMenu(ref: PluginPagesRef, plugin: PluginInfo, { preview, onShow, onKeep, onClose }: PluginPagesActs): PanelView['pages'] {
  const there = declared(ref, plugin)
  const front = frontPluginPage(there)
  if (front === null) return undefined
  const shown = pluginPageId(ref.plugin, front)
  if (there.pages.length === 1 && preview !== shown) return undefined
  const entries: MenuEntry[] = [
    ...there.pages.map((page): MenuEntry => {
      const id = pluginPageId(ref.plugin, page)
      return { kind: 'item', id: `page:${id}`, label: page.title ?? plugin.tabs[page.tab]?.title ?? page.tab, checked: id === shown }
    }),
    { kind: 'separator', id: 'acts' },
    ...(preview === shown ? [{ kind: 'item', id: KEEP, label: 'Keep page' } as const] : []),
    { kind: 'item', id: CLOSE, label: 'Close page' }
  ]
  return {
    label: `${plugin.name} pages`,
    entries,
    onSelect: (item) => {
      if (item === KEEP) onKeep(shown)
      else if (item === CLOSE) onClose(shown)
      else onShow(item.slice('page:'.length))
    }
  }
}

/** The page in front of a plugin's panel. The others go on running, parked by `pluginFrames.ts` as a panel behind another is. */
export function PluginPagesPane({ pages, plugin, onOpenSettings }: { pages: PluginPagesRef; plugin: PluginInfo; onOpenSettings: () => void }): JSX.Element | null {
  const shown = frontPluginPage(declared(pages, plugin))
  const surface = shown === null ? undefined : plugin.tabs[shown.tab]
  if (shown === null || surface === undefined) return null
  return (
    <PluginFrame
      spec={{
        key: pluginPageId(pages.plugin, shown),
        plugin: pages.plugin,
        revision: plugin.revision,
        url: surface.url,
        surface: 'tab',
        name: shown.tab,
        params: shown.params,
        title: shown.title ?? surface.title
      }}
      pluginName={plugin.name}
      onOpenSettings={onOpenSettings}
      className="absolute inset-0"
    />
  )
}
