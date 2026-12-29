import { useEffect, useMemo } from 'react'
import { FlatList, Pressable, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import type { ChangedFile, RecordedEdit } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { changedAtPath, FileEdits, unreadSaid } from '../../../core/src/chat/changed'
import { countsSpoken } from '../../../core/src/chat/diff'
import { Empty } from '../components/Empty'
import { Facts } from '../components/Facts'
import { Icon } from '../components/Icon'
import { Loading } from '../components/Loading'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { clockTime, folderName } from '../hosts/home'
import type { PageProps } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Away } from './Away'
import { Counts, Diff } from './chat/DiffView'
import { More } from './chat/More'
import { useChangedFiles } from './useChangedFiles'

/** The files a session and those below it changed, the latest first. One opens on its changes. */
export function ChangedFilesScreen({ route, navigation }: PageProps<'ChangedFiles'>) {
  const { hostId, sessionId } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  if (!runtime || !host || !state) {
    return (
      <>
        <PageHeader title="Changed files" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return (
    <>
      <PageHeader title="Changed files" facts={[host.name]} />
      {state.state !== 'online' && <Away host={host} state={state} asOf={null} onRetry={() => runtime.retry()} />}
      <List
        host={runtime}
        sessionId={sessionId}
        onOpen={({ path, file }) => navigation.push('File', { hostId, path: file ?? path, changes: { sessionId, path } })}
      />
    </>
  )
}

function List({ host, sessionId, onOpen }: { host: HostRuntime; sessionId: number; onOpen: (file: ChangedFile) => void }) {
  const { bottom } = useSafeAreaInsets()
  const styles = useStyles()
  const changed = useChangedFiles(host, sessionId)
  if (changed === null) return <Loading />
  const unread = unreadSaid(changed.unread)
  return (
    <FlatList
      data={changed.files}
      keyExtractor={({ path }) => path}
      contentContainerStyle={{ paddingBottom: bottom + space.xl }}
      ListEmptyComponent={changed.whole ? <Empty title={unread ?? 'No changed files'} /> : <Loading />}
      ListFooterComponent={
        unread !== null && changed.files.length > 0 ? (
          <Text size="small" tone="fgMuted" style={styles.unread}>
            {unread}
          </Text>
        ) : undefined
      }
      renderItem={({ item }) => <FileRow file={item} onPress={() => onOpen(item)} />}
    />
  )
}

function FileRow({ file: { name, added, removed, deleted, child }, onPress }: { file: ChangedFile; onPress: () => void }) {
  const styles = useStyles()
  const facts = [name.slice(0, Math.max(0, name.length - folderName(name).length)).replace(/[\\/]$/, ''), child, deleted ? 'Deleted' : null]
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[name, child, deleted && 'deleted', countsSpoken({ added, removed })].filter(Boolean).join(', ')}
      onPress={onPress}
      style={styles.row}
    >
      {({ pressed }) => (
        <>
          <View style={[styles.ground, pressed && styles.pressed]} />
          <Icon name="file" size={control.lead} tone="fgMuted" />
          <View style={styles.words}>
            <Text size="word" mono numberOfLines={1} tone={deleted ? 'fgMuted' : 'fg'} style={deleted && styles.deleted}>
              {folderName(name)}
            </Text>
            <Facts facts={facts} />
          </View>
          <Counts added={added} removed={removed} />
        </>
      )}
    </Pressable>
  )
}

interface FileChangesProps {
  host: HostRuntime
  sessionId: number
  /** The file, as the session's list has it. */
  path: string
  /** Where it is, under the page's name. */
  shown: string
}

/** What a session and those below it changed in one file: each edit as its diff, the latest first. */
export function FileChanges({ host, sessionId, path, shown }: FileChangesProps) {
  const styles = useStyles()
  const edits = useMemo(
    () =>
      new FileEdits((before, limit) =>
        host.request('session:fileEdits', { hostSessionId: sessionId, path, limit, ...(before !== undefined && { before }) })
      ),
    [host, sessionId, path]
  )
  const view = useStore(edits.view)
  const changed = useChangedFiles(host, sessionId)
  const file = changed ? changedAtPath(changed.files, path) : undefined
  useEffect(() => {
    if (changed) edits.follow(changed, path)
  }, [edits, changed, path])
  if (view.state === 'reading') return <Loading />
  if (view.state === 'failed') return <Empty title="These changes can’t be shown">{view.trouble ?? undefined}</Empty>
  return (
    <FlatList
      data={view.edits}
      keyExtractor={({ id }) => id}
      contentContainerStyle={styles.edits}
      ListHeaderComponent={
        <Text mono size="meta" tone="fgMuted" selectable style={styles.path}>
          {file?.name ?? shown}
        </Text>
      }
      ListEmptyComponent={view.lost === 0 ? <Empty title="No changes" /> : undefined}
      ListFooterComponent={
        <>
          {view.lost > 0 && (
            <Text size="small" tone="fgMuted" style={styles.end}>
              {view.lost === 1 ? '1 change is no longer recorded.' : `${view.lost} changes are no longer recorded.`}
            </Text>
          )}
          {view.hasEarlier && !view.readsEarlier && <More label="Show earlier changes" onPress={() => edits.showEarlier()} style={styles.end} />}
        </>
      }
      renderItem={({ item }) => <Edit made={item} />}
    />
  )
}

function Edit({ made: { at, session, edit } }: { made: RecordedEdit }) {
  const styles = useStyles()
  return (
    <View style={styles.edit}>
      <View style={styles.head}>
        <Text size="label" numberOfLines={1} accessibilityRole="header" style={styles.who}>
          {session}
        </Text>
        <Text size="small" tone="fgMuted" style={styles.when}>
          {clockTime(at, Date.now())}
        </Text>
        <Counts added={edit.added} removed={edit.removed} />
      </View>
      <Diff edit={edit} />
    </View>
  )
}

const useStyles = makeStyles(({ colors, fills }) => ({
  row: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingVertical: space.sm, paddingHorizontal: space.xl },
  ground: { position: 'absolute', top: 0, bottom: 0, left: 0, right: 0, backgroundColor: fills.plain, opacity: 0 },
  pressed: { opacity: 1 },
  words: { flex: 1, minWidth: 0 },
  deleted: { textDecorationLine: 'line-through' },
  path: { paddingHorizontal: space.xl, paddingBottom: space.md },
  edits: { paddingBottom: space.xxl },
  edit: { borderTopWidth: 1, borderTopColor: colors.border, paddingVertical: space.sm },
  head: { flexDirection: 'row', alignItems: 'center', gap: space.sm, paddingHorizontal: space.md },
  who: { flexShrink: 1, minWidth: 0 },
  when: { flex: 1 },
  unread: { paddingTop: space.md, paddingHorizontal: space.xl },
  end: { paddingTop: space.md, paddingHorizontal: space.md }
}))
