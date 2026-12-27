import { createContext, type ReactNode, use, useCallback, useEffect, useRef, useState } from 'react'
import { Linking, View } from 'react-native'
import { Said, type Saying } from '../components/Said'
import type { HostRuntime } from '../runtime/types'
import { clock } from '../session/clock'
import { makeStyles, useTheme } from '../theme'
import { localLink, type Pages } from './pages'

const PagesContext = createContext<Pages | null>(null)

/** Gives what is in it the pages of the hosts' sessions. */
export function PagesProvider({ pages, children }: { pages: Pages; children: ReactNode }) {
  return <PagesContext value={pages}>{children}</PagesContext>
}

const openOutside = (url: string) => void Linking.openURL(url).catch(() => {})

const LinkContext = createContext<(url: string) => void>(openOutside)

/** Opens a link of what a session or a terminal wrote. */
export const useOpenLink = () => use(LinkContext)

/** How long a page may take before the user is told that it is on its way. */
const SOON = 400

interface LinksProps {
  host: HostRuntime
  /** The session whose links these are, or null for a plain terminal. */
  sessionId: number | null
  children: ReactNode
}

/** Has the links in it that lead to the host's own computer open there, and says over it why one did not. */
export function Links({ host, sessionId, children }: LinksProps) {
  const styles = useStyles()
  const { colors } = useTheme()
  const pages = use(PagesContext)
  if (!pages) throw new Error('Links is drawn outside PagesProvider')
  const [said, setSaid] = useState<Saying | null>(null)
  const gone = useCallback(() => setSaid(null), [])
  const opening = useRef<AbortController | null>(null)
  useEffect(() => () => opening.current?.abort(), [])

  const ground = colors.surface
  const open = useCallback(
    (url: string) => {
      const link = localLink(url)
      if (!link) return openOutside(url)
      opening.current?.abort()
      const now = new AbortController()
      opening.current = now
      setSaid(null)
      const stop = clock.after(SOON, () => setSaid({ text: `Opening port ${link.port}…`, passes: false }))
      void pages.open(host, sessionId, link, ground, now.signal).then((problem) => {
        stop()
        if (!now.signal.aborted) setSaid(problem === null ? null : { text: problem, passes: true })
      })
    },
    [pages, host, sessionId, ground]
  )
  return (
    <LinkContext value={open}>
      <View style={styles.whole}>
        {children}
        {said && <Said said={said} onGone={gone} />}
      </View>
    </LinkContext>
  )
}

const useStyles = makeStyles(() => ({
  whole: { flex: 1 }
}))
