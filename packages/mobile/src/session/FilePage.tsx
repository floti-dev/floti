import { useIsFocused } from '@react-navigation/native'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { FlatList, ScrollView, type ScrollViewInstance, useWindowDimensions, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { type Block, parseNote } from '../../../core/src/chat/markdown'
import { headingSlug, lineOf, type NoteLink } from '../../../core/src/chat/noteLinks'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Icon } from '../components/Icon'
import { Loading } from '../components/Loading'
import { PageHeader } from '../components/PageHeader'
import { Said, type Saying } from '../components/Said'
import { Segments } from '../components/Segments'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState } from '../hosts'
import { folderName } from '../hosts/home'
import type { PageProps } from '../navigation/types'
import { type Host, type HostRuntime, type HostState, RequestFailed } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Away } from './Away'
import { FileChanges } from './ChangedFiles'
import { FilesHostContext, useOpenPath } from './chat/folder'
import { MarkdownView, NoteLinksContext } from './chat/MarkdownView'
import { folderHolding, isAmong, isMarkdown, parentOf, pathIn, type Place } from './files'
import type { GoTo } from './goTo'
import { type HostLinks, pathOf } from './noteLinks'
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
        <PageHeader title={nameOf(panel)} facts={placeOf(panel)} />
      </Pinned>
      <FileView runtime={runtime} host={host} state={state} path={panel.path} showing={showing} />
      <StripFoot strip={{ host: runtime, panels, on: panel.key, tasks: [], goTo }} showing={showing} />
    </>
  )
}

/** One that a chat names, by itself. */
export function FileScreen({ route }: PageProps<'File'>) {
  const { hostId, path, line, heading, atEnd, changes } = route.params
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
  if (changes) {
    return (
      <>
        <EditedFile runtime={runtime} host={host} state={state} path={path} changes={changes} showing={showing} />
        <View style={{ height: bottom }} />
      </>
    )
  }
  return (
    <>
      <PageHeader title={folderName(path)} facts={[host.name, 'File']} />
      <FileView runtime={runtime} host={host} state={state} path={path} at={{ line, heading, atEnd }} showing={showing} />
      <View style={{ height: bottom }} />
    </>
  )
}

type FileOf = Pick<FilePageProps, 'runtime' | 'host' | 'state' | 'showing'> & { path: string }

const SHOWS = [
  { id: 'changes', name: 'Changes' },
  { id: 'file', name: 'File' }
] as const

/** A file on what a session and those below it changed in it, and the file itself behind a switch, while there is one. */
function EditedFile({ runtime, host, state, path, changes, showing }: FileOf & { changes: { sessionId: number; path: string } }) {
  const styles = useStyles()
  const online = state.state === 'online'
  const reading = useFile(runtime, path, online, showing)
  const [shows, setShows] = useState<string>('changes')
  const isThere = reading[0].kind === 'text' || reading[0].kind === 'folder'
  return (
    <>
      <PageHeader title={folderName(path)} facts={[host.name, 'File']}>
        {(isThere || shows === 'file') && <Segments label="Show as" options={SHOWS} chosen={shows} onChoose={setShows} />}
      </PageHeader>
      {shows === 'file' ? (
        <FileBody {...{ runtime, host, state, path, reading }} />
      ) : (
        <>
          {!online && <Away host={host} state={state} asOf={null} onRetry={() => runtime.retry()} />}
          <View style={styles.body}>
            <FileChanges host={runtime} sessionId={changes.sessionId} path={changes.path} shown={path} />
          </View>
        </>
      )}
    </>
  )
}

function FileView({ showing, at, ...of }: FileOf & { at?: Place }) {
  const reading = useFile(of.runtime, of.path, of.state.state === 'online', showing)
  return <FileBody {...of} reading={reading} {...(at && { at })} />
}

interface FileBodyProps extends Omit<FileOf, 'showing'> {
  reading: ReturnType<typeof useFile>
  at?: Place
}

function FileBody({ runtime, host, state, path, reading: [shown, again], at = {} }: FileBodyProps) {
  const styles = useStyles()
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
          // What a file's text names may be from any folder on: only a chat's are links.
          <FilesHostContext value={null}>
            {shown.kind === 'text' && isMarkdown(path) && at.line === undefined ? (
              <Note runtime={runtime} path={path} file={shown} heading={at.heading ?? null} />
            ) : (
              <Shown path={path} file={shown} line={at.line ?? null} atEnd={at.atEnd ?? false} />
            )}
          </FilesHostContext>
        )}
      </View>
    </>
  )
}

type File =
  | { readonly kind: 'text'; readonly text: string; /** The folder it was read from. */ readonly root: string }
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
  if (file.error === null) return { kind: 'text', text: file.content, root }
  // It may be a folder, which is refused as a file.
  const { entries, error } = await host.request('files:dir', { root, relPath: pathIn(root, path) })
  if (error !== null) throw new Error(file.error)
  return { kind: 'folder', entries: entries.map(({ name, directory }) => ({ name, isFolder: directory })) }
}

function Where({ path }: { path: string }) {
  const styles = useStyles()
  return (
    <Text mono size="meta" tone="fgMuted" selectable style={styles.path}>
      {path}
    </Text>
  )
}

/** The host's answer for the links of the note at `path`: null until it is there, and where there is none. */
function useHostLinks(host: HostRuntime, path: string, file: Extract<File, { kind: 'text' }>): readonly [HostLinks | null, () => Promise<HostLinks | null>] {
  const [links, setLinks] = useState<HostLinks | null>(null)
  const coming = useRef<Promise<HostLinks | null>>(Promise.resolve(null))
  const { root, text } = file
  useEffect(() => {
    let left = false
    const asked = host.request('content:render', { scopePath: root, path, source: text }).then(
      (rendered) => rendered.links,
      () => null
    )
    coming.current = asked
    void asked.then((found) => {
      if (!left) setLinks(found)
    })
    return () => {
      left = true
    }
  }, [host, root, path, text])
  return [links, () => coming.current]
}

/** A note, with links that open what the host says they lead to. */
function Note({ runtime, path, file, heading }: { runtime: HostRuntime; path: string; file: Extract<File, { kind: 'text' }>; heading: string | null }) {
  const styles = useStyles()
  const blocks = useMemo(() => parseNote(file.text), [file.text])
  const [links, coming] = useHostLinks(runtime, path, file)
  const [said, setSaid] = useState<Saying | null>(null)
  const gone = useCallback(() => setSaid(null), [])
  const openPath = useOpenPath()
  const scroller = useRef<ScrollViewInstance>(null)
  // The heading it goes to begins a part of its own, whose place is told as it is laid out.
  const [asked, setAsked] = useState(heading)
  const from = asked === null ? 0 : Math.max(0, blocks.findIndex((block) => isHeading(block, asked)))
  const top = useRef(0)
  const wentTo = useRef<string | null>(null)
  const open = (link: NoteLink) => {
    setSaid(null)
    const line = link.place === null ? null : lineOf(link.place)
    if (link.target === '' && line === null) {
      const next = link.place ?? ''
      if (next === asked) scroller.current?.scrollTo({ y: top.current })
      else setAsked(next)
      return
    }
    void coming().then((answer) => {
      const to = pathOf(link, path, answer)
      if (to === null) setSaid({ text: link.isWiki ? `No note called “${link.target}” yet.` : `No file at ${link.target}.`, passes: true })
      else openPath(runtime.id, to, line !== null ? { line } : { heading: link.place ?? undefined })
    })
  }
  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={styles.prose}>
        <Where path={path} />
        <NoteLinksContext value={{ isBroken: (link) => links !== null && pathOf(link, path, links) === null, open }}>
          {from > 0 && (
            <View style={styles.words}>
              <MarkdownView blocks={blocks.slice(0, from)} selectable />
            </View>
          )}
          <View
            key={from}
            style={[styles.words, from > 0 && styles.after]}
            onLayout={({ nativeEvent }) => {
              top.current = nativeEvent.layout.y
              if (asked === null || wentTo.current === asked) return
              wentTo.current = asked
              if (from > 0) scroller.current?.scrollTo({ y: top.current, animated: false })
            }}
          >
            <MarkdownView blocks={blocks.slice(from)} selectable />
          </View>
        </NoteLinksContext>
      </ScrollView>
      {said && <Said said={said} onGone={gone} />}
    </>
  )
}

const isHeading = (block: Block, asked: string): boolean =>
  block.kind === 'heading' && headingSlug(block.spans.map(({ text }) => text).join('')) === headingSlug(asked)

function Shown({ path, file, line, atEnd }: { path: string; file: File; line: number | null; atEnd: boolean }) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const lines = useMemo(() => (file.kind === 'text' && file.text !== '' ? file.text.replace(/\n$/, '').split('\n') : []), [file])
  const list = useRef<FlatList<string>>(null)
  // While the last line is in view, what is written after it is followed.
  const follows = useRef(atEnd)
  const where = <Where path={path} />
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
  // The one a link named is marked, as lines that wrap leave its place a guess.
  const marked = line === null || line > lines.length ? null : line - 1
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
      initialScrollIndex={marked ?? undefined}
      onScrollToIndexFailed={() => {}}
      renderItem={({ item, index }) => (
        <View style={[styles.line, index === marked && styles.marked]}>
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

const useStyles = makeStyles(({ colors, fills }) => ({
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  body: { flex: 1, backgroundColor: colors.bg },
  path: { paddingHorizontal: space.xl, paddingBottom: space.md },
  prose: { paddingBottom: space.xxl },
  words: { paddingHorizontal: space.xl },
  // As far from the block before it as `MarkdownView` puts one from the next.
  after: { paddingTop: 10 },
  lines: { paddingBottom: space.xxl },
  line: { flexDirection: 'row', paddingLeft: space.sm, paddingRight: space.lg },
  marked: { backgroundColor: fills.plain },
  number: { textAlign: 'right', paddingRight: space.md },
  text: { flex: 1, minWidth: 0 },
  entry: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xl },
  name: { flex: 1, minWidth: 0 }
}))
