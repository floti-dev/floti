import { use } from 'react'
import { Pressable, View } from 'react-native'
import { Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { useAppNavigation } from '../navigation/types'
import { PicturesContext } from '../pictures/context'
import type { HostRuntime } from '../runtime/types'
import { GoToContext } from '../session/goTo'
import { artifactKey } from '../session/panels'
import type { Published } from '../../../core/src/chat/rows'
import { makeStyles, radius, space } from '../theme'
import { useArtifactList, useHostArtifacts } from '.'
import { ArtifactPicture } from './ArtifactPicture'

const PICTURE = 92

/** In a session's chat, the artifact a call published, which a tap opens at that version. */
export function ArtifactCard(published: Published) {
  const chat = use(PicturesContext)
  return chat && <Card host={chat.host} {...published} />
}

function Card({ host, id, version }: Published & { host: HostRuntime }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const goTo = use(GoToContext)
  const { artifacts, current } = useArtifactList(useHostArtifacts(host.id))
  const artifact = artifacts?.find((each) => each.id === id)
  const deleted = current && !artifact
  const title = deleted ? 'Deleted' : (artifact?.title ?? 'Artifact')
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Made an artifact, ${title}, version ${version}`}
      accessibilityState={{ disabled: deleted }}
      disabled={deleted}
      onPress={() => {
        if (!goTo?.(artifactKey(id), version)) navigation.navigate('Artifact', { hostId: host.id, artifact: id, version })
      }}
      style={({ pressed }) => [styles.card, pressed && styles.pressed]}
    >
      <ArtifactPicture
        host={host}
        artifact={id}
        version={version}
        kind={artifact?.kind ?? 'html'}
        // Of an older one only the host knows.
        drawn={artifact !== undefined && (artifact.picture || artifact.version !== version)}
        width={PICTURE}
      />
      <View style={styles.text}>
        <Text size="small" tone="fgMuted" numberOfLines={1}>
          Made an artifact
        </Text>
        <Text size="strong" tone={deleted ? 'off' : 'fg'} numberOfLines={1}>
          {title}
        </Text>
        <Text size="small" tone="fgMuted" numberOfLines={1}>{`Version ${version}`}</Text>
      </View>
      {!deleted && <Icon name="chevron" size={18} tone="fgMuted" />}
    </Pressable>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  card: { flexDirection: 'row', alignItems: 'center', gap: space.md, borderRadius: radius.island },
  pressed: { backgroundColor: fills.plain },
  text: { flex: 1, minWidth: 0, gap: 2 }
}))
