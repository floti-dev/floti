import { createContext, useCallback, useEffect, useMemo, useState } from 'react'
import type { PluginLinks } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type PageFinder, pageFinder, pageNames, withLinks } from '../../../core/src/chat/links'
import { useStore } from '../hosts'
import { useAppNavigation } from '../navigation/types'
import { useHostPlugins } from '../plugins'
import type { Params } from '../plugins/calls'
import type { PluginList } from '../plugins/plugins'
import type { HostRuntime, Store } from '../runtime/types'
import { type LinkedPage, pagesOnPhone } from './panels'

const NONE: PluginLinks = { links: [] }
const NO_PLUGINS: Store<PluginList | null> = { get: () => null, subscribe: () => () => {} }

/** The plugin pages a session and those below it are about, the latest first, followed while its page is there. */
export function useLinkedPages(host: HostRuntime, sessionId: number): readonly LinkedPage[] {
  const [held, setHeld] = useState(NONE)
  useEffect(() => {
    const following = host.subscribe(
      'session:links',
      { hostSessionId: sessionId },
      {
        snapshot: setHeld,
        event: (event) => setHeld((now) => withLinks(now, event)),
        // A host before protocol 4.44 has none.
        refused: () => setHeld(NONE)
      }
    )
    return () => {
      following.unsubscribe()
      setHeld(NONE)
    }
  }, [host, sessionId])
  const plugins = useStore(useHostPlugins(host.id)?.list ?? NO_PLUGINS)?.plugins
  return useMemo(() => pagesOnPhone(held.links, plugins ?? []), [held, plugins])
}

/** Opens a linked page over this one, or goes back to it where it is open already. */
export function useOpenLinked(host: HostRuntime): (page: LinkedPage) => void {
  const navigation = useAppNavigation()
  return useCallback(
    ({ link: { plugin, tab, params, title } }) => navigation.navigate('Plugin', { hostId: host.id, plugin, surface: 'tab', name: tab, params: params as Params, title }),
    [navigation, host]
  )
}

/** What makes links of the words that stand for a session's plugin pages, or null where there are none. */
export const LinkedWordsContext = createContext<{ readonly finder: PageFinder; readonly open: (link: string) => void } | null>(null)

/** The same for the same words, whatever else is said of their pages: every row is drawn with it. */
export function useLinkedWords(pages: readonly LinkedPage[], open: (page: LinkedPage) => void) {
  const names = JSON.stringify(pageNames(pages.map(({ link }) => link)))
  const [latest] = useState(() => ({ pages, open }))
  useEffect(() => {
    latest.pages = pages
    latest.open = open
  })
  return useMemo(() => {
    const finder = pageFinder(JSON.parse(names))
    if (finder === null) return null
    const openLinked = (id: string) => {
      const page = latest.pages.find(({ link }) => link.id === id)
      if (page) latest.open(page)
    }
    return { finder, open: openLinked }
  }, [names, latest])
}
