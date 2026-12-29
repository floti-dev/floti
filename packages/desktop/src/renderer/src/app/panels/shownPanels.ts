import { hostOf, LOCAL_HOST_KEY, pluginTabId, standingPanels, type Arrangement } from '@floti/core/types'
import { spelled } from '../sessionOwners'

/** What of one host has a panel on show. */
export interface ShownPanels {
  readonly artifacts: ReadonlySet<string>
  /** Whole paths, as `spelled` writes them. */
  readonly files: ReadonlySet<string>
  /** Web pages, which are this window's own. */
  readonly pages: ReadonlySet<number>
  /** Plugins' pages, by `pluginTabId`. */
  readonly plugins: ReadonlySet<string>
}

export function shownPanels(arrangement: Arrangement, host: string): ShownPanels {
  const artifacts = new Set<string>()
  const files = new Set<string>()
  const pages = new Set<number>()
  const plugins = new Set<string>()
  for (const ref of standingPanels(arrangement)) {
    if (ref.kind === 'browser') {
      if (host === LOCAL_HOST_KEY && ref.page !== undefined) pages.add(ref.page)
    } else if (hostOf(ref) !== host) continue
    else if (ref.kind === 'artifact') artifacts.add(ref.artifact)
    else if (ref.kind === 'file') files.add(spelled(ref.path))
    else if (ref.kind === 'plugin') plugins.add(pluginTabId(ref.plugin, ref.tab, ref.params))
  }
  return { artifacts, files, pages, plugins }
}
