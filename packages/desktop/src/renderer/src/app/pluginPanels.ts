import { paneId, refreshPanels, type Arrangement } from '@floti/core/types'

/** A plugin's page named itself (`floti.surface.setTitle`), or is called by the manifest's title again (null). `key` is its panel's `paneId`. */
export const retitled = (arrangement: Arrangement, key: string, title: string | null): Arrangement =>
  refreshPanels(arrangement, (ref) => (ref.kind === 'plugin' && paneId(ref) === key && ref.title !== title ? { ...ref, title } : ref))
