import {
  activeRef,
  closePanel,
  EMPTY_LAYOUT,
  focusedGroup,
  focusPanel,
  openTab,
  paneId,
  panelsOf,
  placePluginPage,
  pluginPagesId,
  refreshPanels,
  retitlePluginSurface,
  type Arrangement,
  type PaneLayout,
  type PanelRef,
  type PluginPage,
  type PluginPagesRef
} from '@floti/core/types'

/**
 * A plugin's panels: one for each tab it opens, or one that holds its pages in
 * a strip. The strip's own rules (`pluginPages.ts`) are written for a layout,
 * so they are run on one that has the panel alone.
 */
const alone = (ref: PanelRef, op: (layout: PaneLayout) => PaneLayout): PanelRef | null =>
  activeRef(focusedGroup(op(openTab(EMPTY_LAYOUT, ref)))) as PanelRef | null

/** The panel with a plugin's strip of pages, if it has one here. */
export const pagesPanel = (arrangement: Arrangement, plugin: string): PluginPagesRef | undefined =>
  panelsOf(arrangement).find((ref): ref is PluginPagesRef => paneId(ref) === pluginPagesId(plugin))

/** Changes a plugin's strip of pages. Its panel closes with the last of them. */
export function changePages(arrangement: Arrangement, plugin: string, op: (layout: PaneLayout) => PaneLayout): Arrangement {
  const ref = pagesPanel(arrangement, plugin)
  if (ref === undefined) return arrangement
  const next = alone(ref, op)
  return next === null ? closePanel(arrangement, paneId(ref)) : refreshPanels(arrangement, (each) => (each === ref ? next : each))
}

/** Opens a page in a strip that is here, in place of its `preview` unless it is to `keep`. */
export function openInStrip(
  arrangement: Arrangement,
  strip: PluginPagesRef,
  page: PluginPage,
  preview: string | null,
  keep: boolean
): { arrangement: Arrangement; preview: string | null } {
  const placed = placePluginPage(openTab(EMPTY_LAYOUT, strip), strip.plugin, page, preview, keep)
  const changed = changePages(arrangement, strip.plugin, () => placed.layout)
  return { arrangement: focusPanel(changed, paneId(strip)), preview: placed.preview }
}

/** A plugin's page or panel renamed itself. */
export const retitled = (arrangement: Arrangement, key: string, title: string | null): Arrangement =>
  refreshPanels(arrangement, (ref) =>
    ref.kind === 'plugin' || ref.kind === 'plugin-pages'
      ? (alone(ref, (layout) => retitlePluginSurface(layout, key, title)) ?? ref)
      : ref
  )
