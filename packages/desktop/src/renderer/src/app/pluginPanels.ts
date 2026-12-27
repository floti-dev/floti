import {
  closePanel,
  focusPanel,
  paneId,
  panelsOf,
  placePluginPage,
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

/** Opens a page in a panel that is here, in place of its `preview` unless it is to `keep`. */
export function openInStrip(
  arrangement: Arrangement,
  strip: PluginPagesRef,
  page: PluginPage,
  preview: string | null,
  keep: boolean
): { arrangement: Arrangement; preview: string | null } {
  const placed = placePluginPage(strip, page, preview, keep)
  const changed = changePages(arrangement, strip.plugin, () => placed.strip)
  return { arrangement: focusPanel(changed, paneId(strip)), preview: placed.preview }
}

/** A plugin's page or panel renamed itself. */
export const retitled = (arrangement: Arrangement, key: string, title: string | null): Arrangement =>
  refreshPanels(arrangement, (ref) => retitlePluginSurface(ref, key, title))
