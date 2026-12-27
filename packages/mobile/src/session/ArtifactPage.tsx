import { useState } from 'react'
import { Pressable, View } from 'react-native'
import { useArtifactShares, useHostArtifacts } from '../artifacts'
import { ArtifactBody, Public } from '../artifacts/ArtifactScreen'
import { changeOf, draftWith } from '../artifacts/list'
import { isPublic } from '../artifacts/sharing'
import { Button } from '../components/Button'
import { Icon } from '../components/Icon'
import { IconButton } from '../components/IconButton'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useAppNavigation } from '../navigation/types'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Away } from './Away'
import { outboxOf } from './chat/outboxes'
import type { GoTo } from './goTo'
import { Pinned } from './Pager'
import { type ArtifactPanel, nameOf, type Panel, placeOf, sessionKey } from './panels'
import { StripFoot } from './Strip'

interface ArtifactPageProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  panel: ArtifactPanel
  panels: readonly Panel[]
  goTo: GoTo
  /** The session its page was gone to from. */
  /** Where it is one of the pages. */
  page: { sessionId: number | null; group?: string | undefined }
  /** The one chosen, or the newest. */
  version: number | undefined
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
}

/** An artifact among the pages of the session that made it. */
export function ArtifactPage({ runtime, host, state, panel, panels, goTo, page, version, showing }: ArtifactPageProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const of = useHostArtifacts(host.id)
  const shares = useArtifactShares(of)
  const [whole, setWhole] = useState(false)
  const { artifact, maker, key } = panel
  const shown = version ?? artifact.version
  const askForChanges = () => {
    if (!maker) return
    const outbox = outboxOf(runtime, maker.id)
    outbox.write(draftWith(outbox.view.get().draft, changeOf(artifact)))
    goTo(sessionKey(maker.id))
  }
  return (
    <>
      <Pinned style={styles.head}>
        <PageHeader title={nameOf(panel)} detail={placeOf(panel)} />
        <View style={styles.bar}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`Version ${shown}, choose another`}
            onPress={() => navigation.navigate('ArtifactVersions', { hostId: host.id, artifact: artifact.id, shown, page: { ...page, panel: key } })}
            style={styles.version}
          >
            {({ pressed }) => (
              <>
                <Icon name="history" size={16} tone={pressed ? 'fg' : 'fgMuted'} />
                <Text size="secondary" tone={pressed ? 'fg' : 'soft'}>{`Version ${shown}`}</Text>
                <Icon name="collapse" size={14} tone={pressed ? 'fg' : 'fgMuted'} />
              </>
            )}
          </Pressable>
          {isPublic(shares, artifact.id) && <Public />}
          <View style={styles.room} />
          <IconButton icon="share" label="Share" onPress={() => navigation.navigate('ArtifactShare', { hostId: host.id, artifact: artifact.id })} />
          {maker && <Button small kind="quiet" icon="pencil" label="Ask for changes" onPress={askForChanges} />}
        </View>
      </Pinned>
      {state.state !== 'online' && (
        <Away
          host={host}
          state={state}
          asOf={null}
          note={whole ? 'This page is the copy on your phone.' : null}
          onRetry={() => runtime.retry()}
        />
      )}
      <View style={styles.body}>
        {of && <ArtifactBody key={shown} of={of} host={host} state={state} artifact={artifact.id} version={shown} onWhole={setWhole} />}
      </View>
      <StripFoot strip={{ host: runtime, panels, on: key, tasks: [], goTo }} showing={showing} />
    </>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  bar: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: space.sm, paddingLeft: space.xl, paddingRight: space.xs },
  room: { flex: 1 },
  version: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: space.sm },
  body: { flex: 1, backgroundColor: colors.bg }
}))
