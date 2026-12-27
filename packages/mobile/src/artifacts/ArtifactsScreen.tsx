import { memo, useCallback, useState } from 'react'
import { Keyboard, Pressable, SectionList, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Empty } from '../components/Empty'
import { tabFoot } from '../components/foot'
import { BackendMark, Icon } from '../components/Icon'
import { HostRing } from '../components/Marks'
import { TabHead, WIDEST } from '../components/Page'
import { Search } from '../components/Search'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useNow, useStore } from '../hosts'
import { agoOf } from '../history/past'
import { whyAway } from '../launch/reasons'
import { useAppNavigation } from '../navigation/types'
import { artifactKey, makerOf } from '../session/panels'
import { useBackendName } from '../session/parts'
import { control, makeStyles, space } from '../theme'
import { useAllArtifacts } from '.'
import { ArtifactPicture } from './ArtifactPicture'
import type { HostArtifacts, KeptArtifact } from './artifacts'
import { listOf, order, ORDERS } from './list'
import { isPublic } from './sharing'

/** How often the ages on the page move. */
const TICK = 60_000

const PICTURE = 120

/** The artifacts of every host, under the host they are on, and a search over them. */
export function ArtifactsScreen() {
  const styles = useStyles()
  const { top, bottom } = useSafeAreaInsets()
  const hosts = useAllArtifacts()
  const by = useStore(order)
  const now = useNow(TICK)
  const [typed, setTyped] = useState('')
  const navigation = useAppNavigation()
  const searching = typed.trim() !== ''
  const all = hosts.map(({ of, list }) => ({ of, list, data: listOf(list.artifacts ?? [], typed, by) }))
  // One that has none says so only by its absence, and one that has not said is there to say why.
  const sections = all.filter(({ list, data }) => data.length > 0 || (!searching && (list.tooOld || list.artifacts === null)))
  const open = useCallback(
    ({ host }: HostArtifacts, artifact: KeptArtifact) => {
      // The search's keyboard would stay up over what opens.
      Keyboard.dismiss()
      // Its page is among its session's while that runs.
      const maker = makerOf(host.sessions.get().list, artifact)
      if (maker) navigation.navigate('Session', { hostId: host.id, sessionId: maker.id, panel: artifactKey(artifact.id) })
      else navigation.navigate('Artifact', { hostId: host.id, artifact: artifact.id })
    },
    [navigation]
  )
  const first = sections.find(({ data }) => data.length > 0)
  return (
    <View style={[styles.page, { paddingTop: top }]}>
      <SectionList
        sections={sections}
        contentContainerStyle={[styles.content, { paddingBottom: tabFoot(bottom) }]}
        keyExtractor={({ id }) => id}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        stickySectionHeadersEnabled={false}
        // Its pictures are read as they are drawn.
        initialNumToRender={8}
        windowSize={5}
        ListHeaderComponent={
          <>
            <TabHead title="Artifacts" />
            <View style={styles.find}>
              <Search placeholder="Find artifact" value={typed} onChange={setTyped} />
            </View>
          </>
        }
        renderSectionHeader={({ section }) => (
          <HostHead of={section.of} order={section === first ? ORDERS[by] : null} onOrder={() => navigation.navigate('ArtifactOrder')} />
        )}
        renderItem={({ item, section }) => <ArtifactRow of={section.of} artifact={item} now={now} onOpen={open} />}
        ListEmptyComponent={<Empty title={searching ? 'No matches' : 'No artifacts yet'} />}
      />
    </View>
  )
}

interface HostHeadProps {
  of: HostArtifacts
  /** The order the lists are in, where it is changed from here. */
  order: string | null
  onOrder: () => void
}

/** A host's name, and why there is nothing under it where its artifacts are not known. */
function HostHead({ of, order, onOrder }: HostHeadProps) {
  const styles = useStyles()
  const host = useHostDetails(of.host)
  const state = useHostState(of.host)
  const { artifacts, tooOld } = useStore(of.list)
  if (!host || !state) return null
  const why = tooOld ? 'Update Floti on this computer.' : artifacts === null ? (whyAway(state, host) ?? 'Loading artifacts…') : null
  return (
    <View style={styles.host}>
      <View style={[styles.hostLine, why === null && styles.hostTouch]}>
        <HostRing state={state} />
        <Text size="label" tone="fgMuted" numberOfLines={1} accessibilityRole="header" style={styles.hostName}>
          {host.name}
        </Text>
        {order !== null && (
          <Pressable accessibilityRole="button" accessibilityLabel={`Order, ${order}`} onPress={onOrder} hitSlop={4} style={styles.order}>
            {({ pressed }) => (
              <>
                <Text size="label" tone={pressed ? 'fg' : 'fgMuted'}>
                  {order}
                </Text>
                <Icon name="collapse" size={16} tone={pressed ? 'fg' : 'fgMuted'} />
              </>
            )}
          </Pressable>
        )}
      </View>
      {why !== null && (
        <Text size="small" tone="fgMuted">
          {why}
        </Text>
      )}
    </View>
  )
}

interface ArtifactRowProps {
  of: HostArtifacts
  artifact: KeptArtifact
  now: number
  onOpen: (of: HostArtifacts, artifact: KeptArtifact) => void
}

const ArtifactRow = memo(function ArtifactRow({ of, artifact, now, onOpen }: ArtifactRowProps) {
  const styles = useStyles()
  const { host } = of
  const { id, title, kind, version, backend, sessionTitle, updatedAt, picture } = artifact
  const program = useBackendName(host, backend) ?? backend
  const by = [program, sessionTitle].filter(Boolean).join(' · ')
  const open = isPublic(useStore(of.shares), id)
  const age = agoOf(Date.parse(updatedAt) + host.ahead(), now)
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[title, open && 'Public', by, age].filter(Boolean).join(', ')}
      onPress={() => onOpen(of, artifact)}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <ArtifactPicture host={host} artifact={id} version={version} kind={kind} drawn={picture} width={PICTURE} />
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {title}
        </Text>
        <View style={styles.by}>
          <BackendMark backend={backend} size={14} />
          <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.byText}>
            {by}
          </Text>
        </View>
        <View style={styles.by}>
          {open && (
            <Text size="small" tone="warn">
              Public
            </Text>
          )}
          <Text size="small" tone="fgSubtle">
            {age}
          </Text>
        </View>
      </View>
    </Pressable>
  )
})

const useStyles = makeStyles(({ fills }) => ({
  page: { flex: 1 },
  content: { width: '100%', maxWidth: WIDEST, alignSelf: 'center' },
  find: { paddingHorizontal: space.xl, paddingTop: 9 },
  host: { gap: 6, paddingHorizontal: space.xl, paddingTop: space.sm },
  hostLine: { flexDirection: 'row', alignItems: 'center', gap: 7 },
  // As high with nothing to press in it, so that every list begins as far under its name.
  hostTouch: { minHeight: control.touch },
  hostName: { flex: 1, minWidth: 0 },
  order: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: space.sm },
  row: { flexDirection: 'row', alignItems: 'center', gap: 14, paddingHorizontal: space.xl, paddingVertical: 9 },
  pressed: { backgroundColor: fills.plain },
  text: { flex: 1, minWidth: 0, gap: space.xs },
  by: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  byText: { flex: 1, minWidth: 0 }
}))
