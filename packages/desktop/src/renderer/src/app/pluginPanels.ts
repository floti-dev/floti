import {
  closePanel,
  focusPanel,
  paneId,
  panelsOf,
  placePluginPage,
  replacePluginPage,
  pluginPagesId,
  refreshPanels,
  retitlePluginSurface,
  type Arrangement,
  type PluginPage,
  type PluginPagesRef
} from '@floti/core/types'

/** A plugin's panels: one for each tab it opens, or one that holds its pages (`pluginPages.ts`). */

/** The panel with a plugin's pages, if it has one here. */
export const pagesPanel = (arrangement: Arrangement, plugin: string): PluginPagesRef | undefined =>
  panelsOf(arrangement).find((ref): ref is PluginPagesRef => paneId(ref) === pluginPagesId(plugin))

/** Changes a plugin's pages. Its panel closes with the last of them. */
export function changePages(
  arrangement: Arrangement,
  plugin: string,
  op: (strip: PluginPagesRef) => PluginPagesRef | null
): Arrangement {
  const ref = pagesPanel(arrangement, plugin)
  if (ref === undefined) return arrangement
  const next = op(ref)
  return next === null ? closePanel(arrangement, paneId(ref)) : refreshPanels(arrangement, (each) => (each === ref ? next : each))
}

/** Opens a page in the panel a plugin has here, in place of its preview unless it is to `keep`. The page that was in front is behind it. */
export function openInStrip(arrangement: Arrangement, plugin: string, page: PluginPage, keep: boolean): Arrangement {
  const id = pluginPagesId(plugin)
  return focusPanel(replacePluginPage(arrangement, id, (strip) => placePluginPage(strip, page, keep)), id)
}

/** A plugin's page or panel renamed itself. */
export const retitled = (arrangement: Arrangement, key: string, title: string | null): Arrangement =>
  refreshPanels(arrangement, (ref) => retitlePluginSurface(ref, key, title))
