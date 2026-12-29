import { useEffect, useState } from 'react'
import { withLinks, type PluginLink, type PluginLinks } from '@floti/core/chat'
import { hostChats } from '../bridge'

const NONE: PluginLinks = { links: [] }

/** The plugin pages a session and those below it are about, the latest first, followed for as long as this is drawn. */
export function useSessionLinks(host: string, session: number): readonly PluginLink[] {
  const [held, setHeld] = useState(NONE)
  useEffect(() => {
    const following = hostChats(host).follow('session:links', session, {
      snapshot: setHeld,
      event: (event) => setHeld((now) => withLinks(now, event)),
      // A host before protocol 4.44 has none.
      refused: () => setHeld(NONE)
    })
    return () => {
      following.unsubscribe()
      setHeld(NONE)
    }
  }, [host, session])
  return held.links
}
