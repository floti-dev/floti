import { useIsFocused } from '@react-navigation/native'
import { useEffect, useMemo, useRef, useState } from 'react'
import { FlatList, ScrollView, useWindowDimensions, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { parse } from '../../../core/src/chat/markdown'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Icon } from '../components/Icon'
import { Loading } from '../components/Loading'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState } from '../hosts'
import { folderName } from '../hosts/home'
import type { PageProps } from '../navigation/types'
import { type Host, type HostRuntime, type HostState, RequestFailed } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Away } from './Away'
import { FilesHostContext } from './chat/folder'
import { MarkdownView } from './chat/MarkdownView'
import { folderHolding, isAmong, isMarkdown, parentOf, pathIn } from './files'
import type { GoTo } from './goTo'
import { Pinned } from './Pager'
import { type FilePanel, nameOf, type Panel, placeOf } from './panels'
import { StripFoot } from './Strip'

interface FilePageProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  panel: FilePanel
  panels: readonly Panel[]
  goTo: GoTo
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
}

/** A file or a folder of the computer, to read, among a session's pages. */
export function FilePage({ runtime, host, state, panel, panels, goTo, showing }: FilePageProps) {
  const styles = useStyles()
  return (
    <>
      <Pinned style={styles.head}>
        <PageHeader title={nameOf(panel)} detail={placeOf(panel)} />
      </Pinned>
      <FileView runtime={runtime} host={host} state={state} path={panel.path} showing={showing} />
      <StripFoot strip={{ host: runtime, panels, on: panel.key, tasks: [], goTo }} showing={showing} />
    </>
  )
}

/** One that a chat names, by itself. */
export function FileScreen({ route }: PageProps<'File'>) {
  const { hostId, path, atEnd } = route.params
  const { bottom } = useSafeAreaInsets()
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  const showing = useIsFocused()
  if (!runtime || !host || !state) {
    return (
      <>
        <PageHeader title="File" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return (
    <>
      <PageHeader title={folderName(path)} detail={`${host.name} · File`} />
      <FileView runtime={runtime} host={host} state={state} path={path} showing={showing} atEnd={atEnd} />
      <View style={{ height: bottom }} />
    </>
  )
}

interface FileViewProps extends Pick<FilePageProps, 'runtime' | 'host' | 'state' | 'showing'> {
  path: string
  /** Opens at the last line. */
  atEnd?: boolean | undefined
}

function FileView({ runtime, host, state, path, showing, atEnd = false }: FileViewProps) {
  const styles = useStyles()
  const [shown, again] = useFile(runtime, path, state.state === 'online', showing)
  return (
    <>
      {state.state !== 'online' && <Away host={host} state={state} asOf={null} onRetry={() => runtime.retry()} />}
      <View style={styles.body}>
        {shown.kind === 'loading' ? (
          state.state === 'online' && <Loading />
        ) : shown.kind === 'failed' ? (
          <Empty title="This file can’t be shown" action={<Button small icon="refresh" label="Reload" onPress={again} />}>
            {shown.why}
          </Empty>
        ) : (
          // What a file names may be from any folder on: only a chat's are links.
          <FilesHostContext value={null}>
            <Shown path={path} file={shown} atEnd={atEnd} />
          </FilesHostContext>
        )}
      </View>
    </>
  )
}

type File =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'folder'; readonly entries: readonly { readonly name: string; readonly isFolder: boolean }[] }

type Reading = File | { readonly kind: 'loading' } | { readonly kind: 'failed'; readonly why: string }

/**
 * What is at `path`: read as its page is made, anew each time the user comes
 * back to it, and again whenever the host says it changed while they look.
 */
function useFile(host: HostRuntime, path: string, online: boolean, showing: boolean): readonly [Reading, () => void] {
  const [reading, setReading] = useState<Reading>({ kind: 'loading' })
  const [turn, setTurn] = useState(0)
  const wasRead = useRef(false)
  useEffect(() => {
    if (!online) return
    let left = false
    let isReading = false
    let isStale = false
    const settle = (next: Reading | null) => {
      if (left) return
      if (next) {
        wasRead.current = true
        setReading(next)
      }
      isReading = false
      if (isStale) look()
    }
    // One at a time: a file that grows faster than it is read is still drawn.
    const look = () => {
      isStale = isReading
      if (isReading) return
      isReading = true
      read(host, path).then(settle, (error: unknown) => {
        // The next connection asks again.
        const isAway = error instanceof RequestFailed && error.kind === 'offline'
        settle(isAway ? null : { kind: 'failed', why: error instanceof Error ? error.message : String(error) })
      })
    }
    const watch = (roots: string[]) => {
      // Without it the file is read as it is, and again when the user comes back.
      host.request('files:watch', { roots }).catch(() => undefined)
    }
    const following = showing
      ? host.subscribe('files:changed', null, {
          event: ({ paths }) => {
            if (isAmong(paths, path)) look()
          }
        })
      : null
    if (following) watch([parentOf(path)])
    if (showing || !wasRead.current) look()
    return () => {
      left = true
      if (!following) return
      following.unsubscribe()
      watch([])
    }
  }, [host, path, online, showing, turn])
  return [reading, () => setTurn(turn + 1)]
}

async function read(host: HostRuntime, path: string): Promise<File> {
  // Of the folders the host knows, the one it is in: git compares it with that one. A session's is one.
  const known = folderHolding(host.sessions.get().list.map(({ folder }) => folder), path)
  const root = known ?? folderHolding((await host.request('content:scopes', null)).map((scope) => scope.path), path) ?? parentOf(path)
  const file = await host.request('files:read', { root, path })
  if (!file.exists) throw new Error('There is nothing at this path.')
  if (file.tooLarge) throw new Error('It is over 5 MB.')
  if (file.binary) throw new Error('It is not text.')
  if (file.error === null) return { kind: 'text', text: file.content }
  // It may be a folder, which is refused as a file.
  const { entries, error } = await host.request('files:dir', { root, relPath: pathIn(root, path) })
  if (error !== null) throw new Error(file.error)
  return { kind: 'folder', entries: entries.map(({ name, directory }) => ({ name, isFolder: directory })) }
}

function Shown({ path, file, atEnd }: { path: string; file: File; atEnd: boolean }) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const blocks = useMemo(() => (file.kind === 'text' && isMarkdown(path) ? parse(file.text) : null), [file, path])
  const lines = useMemo(() => (file.kind === 'text' && !blocks && file.text !== '' ? file.text.replace(/\n$/, '').split('\n') : []), [file, blocks])
  const list = useRef<FlatList<string>>(null)
  // While the last line is in view, what is written after it is followed.
  const follows = useRef(atEnd)
  const where = (
    <Text mono size="meta" tone="fgMuted" selectable style={styles.path}>
      {path}
    </Text>
  )
  if (blocks) {
    return (
      <ScrollView contentContainerStyle={styles.prose}>
        {where}
        <View style={styles.words}>
          <MarkdownView blocks={blocks} selectable />
        </View>
      </ScrollView>
    )
  }
  if (file.kind === 'folder') {
    return (
      <FlatList
        data={file.entries}
        keyExtractor={({ name }) => name}
        ListHeaderComponent={where}
        contentContainerStyle={styles.lines}
        ListEmptyComponent={<Empty title="Nothing in this folder" />}
        renderItem={({ item: { name, isFolder } }) => (
          <View style={styles.entry}>
            <Icon name={isFolder ? 'folder' : 'file'} size={control.lead} tone="fgMuted" />
            <Text size="word" mono numberOfLines={1} style={styles.name}>
              {name}
            </Text>
          </View>
        )}
      />
    )
  }
  const numbers = (String(lines.length).length * DIGIT + space.md) * Math.max(1, fontScale)
  return (
    <FlatList
      ref={list}
      data={lines}
      onScroll={({ nativeEvent: { contentOffset, contentSize, layoutMeasurement } }) => {
        follows.current = contentSize.height - layoutMeasurement.height - contentOffset.y < END_WITHIN
      }}
      onContentSizeChange={() => {
        if (follows.current) list.current?.scrollToEnd({ animated: false })
      }}
      ListEmptyComponent={<Empty title="This file is empty" />}
      keyExtractor={(_, index) => String(index)}
      ListHeaderComponent={where}
      contentContainerStyle={styles.lines}
      initialNumToRender={60}
      renderItem={({ item, index }) => (
        <View style={styles.line}>
          <Text mono size="meta" tone="fgSubtle" style={[styles.number, { width: numbers }]}>
            {index + 1}
          </Text>
          {/* A long one wraps, so nothing scrolls sideways. */}
          <Text mono size="meta" selectable style={styles.text}>
            {item}
          </Text>
        </View>
      )}
    />
  )
}

/** How near the end counts as at it, in dp. */
const END_WITHIN = 48

/** How wide a digit of a line's number is, in dp. */
const DIGIT = 7.5

const useStyles = makeStyles(({ colors }) => ({
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  body: { flex: 1, backgroundColor: colors.bg },
  path: { paddingHorizontal: space.xl, paddingBottom: space.md },
  prose: { paddingBottom: space.xxl },
  words: { paddingHorizontal: space.xl },
  lines: { paddingBottom: space.xxl },
  line: { flexDirection: 'row', paddingLeft: space.sm, paddingRight: space.lg },
  number: { textAlign: 'right', paddingRight: space.md },
  text: { flex: 1, minWidth: 0 },
  entry: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xl },
  name: { flex: 1, minWidth: 0 }
}))
