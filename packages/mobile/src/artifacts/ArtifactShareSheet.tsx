import { useState } from 'react'
import { Linking, View } from 'react-native'
import type { ArtifactShareLink } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button, Buttons } from '../components/Button'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useCopy } from '../components/useCopy'
import { useHostDetails, useHostState } from '../hosts'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import { makeStyles, space } from '../theme'
import { useArtifactList, useArtifactShares, useHostArtifacts } from '.'
import { isLink, linksOf, saysOf } from './sharing'

/** What an artifact is shared by: a link on the user's tailnet, one for anybody, or both. */
export function ArtifactShareSheet({ navigation, route }: PageProps<'ArtifactShare'>) {
  const styles = useStyles()
  const { hostId, artifact } = route.params
  const of = useHostArtifacts(hostId)
  const shares = useArtifactShares(of)
  const host = useHostDetails(of?.host ?? null)
  const state = useHostState(of?.host ?? null)
  const title = useArtifactList(of).artifacts?.find(({ id }) => id === artifact)?.title ?? 'artifact'
  const [asking, setAsking] = useState<'tailnet' | 'public' | null>(null)
  const [refusal, setRefusal] = useState<string | null>(null)
  const away = host && state ? whyAway(state, host) : 'This computer was removed.'
  const links = linksOf(shares, artifact)
  const section = (reach: 'tailnet' | 'public') => (
    <LinkSection
      isPublic={reach === 'public'}
      link={links?.[reach]}
      on={shares?.on === true}
      asking={asking === reach}
      off={asking !== null || away !== null}
      cannot={shares?.problem != null}
      onShare={(share) => {
        if (!of) return
        setAsking(reach)
        setRefusal(null)
        of.host
          .request('artifacts:share', { artifact, share, public: reach === 'public' })
          .catch((error: unknown) => setRefusal(whyFailed(error, of.host.host.get())))
          .finally(() => setAsking(null))
      }}
    />
  )
  const problem = away ?? shares?.problem ?? null
  return (
    <Sheet title={`Share ${title}`} detail="Latest version">
      {problem !== null && (
        <Text size="secondary" tone="warn" accessibilityLiveRegion="polite">
          {problem}
        </Text>
      )}
      {shares?.on === true ? (
        <>
          {section('tailnet')}
          <View style={styles.line} />
          {section('public')}
        </>
      ) : (
        away === null && (
          <>
            <Text size="secondary" tone="fgMuted">
              {shares ? 'Share web pages is off. Turn it on in Settings on your computer.' : 'This computer can’t share artifacts.'}
            </Text>
            {isLink(links?.tailnet) && section('tailnet')}
            {isLink(links?.public) && section('public')}
          </>
        )
      )}
      {refusal !== null && (
        <Text size="secondary" tone="danger" accessibilityLiveRegion="polite" selectable>
          {refusal}
        </Text>
      )}
      <Buttons>
        <Button kind="quiet" label="Cancel" onPress={() => navigation.goBack()} />
      </Buttons>
    </Sheet>
  )
}

interface LinkSectionProps {
  isPublic: boolean
  link: ArtifactShareLink | null | undefined
  on: boolean
  /** What was asked of it is on its way. */
  asking: boolean
  off: boolean
  /** Its host can share nothing now, but stops what it has. */
  cannot: boolean
  onShare: (share: boolean) => void
}

function LinkSection({ isPublic, link, on, asking, off, cannot, onShare }: LinkSectionProps) {
  const styles = useStyles()
  const address = link?.address ?? null
  const allowAt = link?.allowAt ?? null
  const { copied, copy } = useCopy(address ?? '')
  const is = isLink(link)
  return (
    <View style={styles.section}>
      <View style={styles.name}>
        <Text size="strong" tone={isPublic ? 'warn' : 'fg'} accessibilityRole="header">
          {isPublic ? 'Public' : 'Tailnet'}
        </Text>
        {isPublic && (
          <Text size="secondary" tone="fgMuted">
            Anyone with the link
          </Text>
        )}
      </View>
      {address === null ? (
        <Text size="secondary" tone="fgMuted" accessibilityLiveRegion="polite">
          {on ? saysOf(link, asking) : 'Opens again once it is on'}
        </Text>
      ) : (
        <Text mono size="secondary" selectable>
          {address}
        </Text>
      )}
      {isPublic && link?.settling && (
        <Text size="small" tone="fgMuted">
          Can take a minute to open the first time
        </Text>
      )}
      <View style={[styles.acts, is && styles.quiet]}>
        {address !== null && (
          <>
            <Button small kind="quiet" icon="external" label="Open" onPress={() => open(address)} />
            <Button small kind="quiet" icon="copy" label={copied ? 'Copied' : 'Copy link'} onPress={copy} />
          </>
        )}
        {allowAt !== null && <Button small kind="quiet" label="Allow in Tailscale" onPress={() => open(allowAt)} />}
        <View style={styles.room} />
        <Button small kind={is ? 'quiet' : 'plain'} label={is ? 'Stop sharing' : 'Share'} disabled={off || (cannot && !is)} onPress={() => onShare(!is)} />
      </View>
    </View>
  )
}

const open = (address: string) => void Linking.openURL(address).catch(() => {})

const useStyles = makeStyles(({ colors }) => ({
  section: { gap: space.sm },
  name: { flexDirection: 'row', alignItems: 'baseline', gap: space.sm },
  // A quiet button's label begins and ends where the text over it does.
  acts: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', marginLeft: -14 },
  quiet: { marginRight: -14 },
  room: { flex: 1 },
  line: { height: 1, backgroundColor: colors.border }
}))
