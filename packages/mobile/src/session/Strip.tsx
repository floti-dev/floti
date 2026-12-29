import { useEffect, useState } from 'react'
import { BackHandler, Keyboard, Platform, Pressable, ScrollView, useWindowDimensions, Vibration, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import type { BackgroundTask, ChangedFiles } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { waitsOnLine } from '../../../core/src/attention/waits'
import { OnSheet } from '../components/ground'
import { Facts } from '../components/Facts'
import { BackendMark, Icon } from '../components/Icon'
import { glyphTone, STATE_WORDS, StateDot } from '../components/Marks'
import { RowAnswers } from '../components/RowAnswers'
import { TAP } from '../components/SessionRow'
import { Text } from '../components/Text'
import { useNow, useStore } from '../hosts'
import { commandInRow } from '../hosts/asking'
import { ago, isLive } from '../hosts/home'
import { useAppNavigation } from '../navigation/types'
import { PluginIcon } from '../plugins/PluginIcon'
import type { HostRuntime, HostSession } from '../runtime/types'
import { control, makeStyles, radius, space } from '../theme'
import { doingOf, type Task, taskDoes, tasksOf } from './agents'
import { useOpenFile } from './chat/folder'
import { useOpenLinked } from './linkedPages'
import { Pinned } from './Pager'
import { hasChanged, hasStrip, kindOf, type LinkedPage, nameOf, type Panel, type SessionPanel, type StripRow, stripRows, stripSays } from './panels'
import { headingOf, wantsLine } from './prompt'

/** How often the times are told again, in ms. */
const TICK = 15_000

/** A subagent's state: one is told of only while it works. */
const WORKING = { state: 'working' } as const

/** The most of the screen's height that the unfolded lines take. */
const MOST = 0.55

/** How many plugins' pages have a line at once. */
const LISTED = 5

/** What the strip on a page is of. */
export interface Strip {
  readonly host: HostRuntime
  readonly panels: readonly Panel[]
  /** The page it stands on. */
  readonly on: string
  /** What the agent on that page runs by its own means. */
  readonly tasks: readonly Task[]
  /** What the session of that page and those below it changed, where it is a session's: `files` is null where that is not known. */
  readonly changed?: { readonly sessionId: number; readonly files: ChangedFiles | null }
  /** The plugin pages the session of that page and those below it are about. */
  readonly linked?: { readonly sessionId: number; readonly pages: readonly LinkedPage[] }
  readonly goTo: (key: string) => void
}

/** What a session's agent runs in the background, followed while its page is there. */
export function useTasks(host: HostRuntime, sessionId: number): readonly Task[] {
  const { list } = useStore(host.sessions)
  const [tasks, setTasks] = useState<readonly BackgroundTask[] | null>(null)
  useEffect(() => {
    const following = host.subscribe(
      'session:tasks',
      { hostSessionId: sessionId },
      {
        snapshot: (now) => setTasks(now.tasks),
        event: (now) => setTasks(now.tasks),
        refused: () => setTasks(null)
      }
    )
    return () => following.unsubscribe()
  }, [host, sessionId])
  // Nothing runs on once the session is not in the list. While the host is away, the list is its last.
  return tasksOf(
    tasks,
    list.find(({ id }) => id === sessionId),
    host.ahead()
  )
}

/** The strip over a message box, folded until it is pressed. It is nothing where there is nothing to say. */
export function StripOver({ strip, showing }: { strip: Strip | null; showing: boolean }) {
  const [open, setOpen] = useState(false)
  if (!strip) return null
  return (
    <StripView
      strip={strip}
      open={open && showing}
      onOpen={(open) => {
        // Its lines have no room over a keyboard.
        if (open) Keyboard.dismiss()
        setOpen(open)
      }}
    />
  )
}

interface StripViewProps {
  strip: Strip
  /** Whether it is unfolded. */
  open: boolean
  onOpen: (open: boolean) => void
}

/**
 * The map of the pages, on the top edge of the sheet at a page's foot. Folded
 * it says which page this is, who works and who needs the user; unfolded each
 * page has a line, which goes to it, and what one asks can be answered there.
 */
export function StripView({ strip, open, onOpen }: StripViewProps) {
  const { host, panels, on, tasks, changed, linked, goTo } = strip
  const navigation = useAppNavigation()
  const openLinked = useOpenLinked(host)
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const now = useNow(TICK)
  const live = isLive({ state: useStore(host.state), sessions: useStore(host.sessions) })
  const programs = useStore(host.facts)?.backends ?? []
  const says = stripSays(panels, on, tasks, live)
  useEffect(() => {
    if (!open) return
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      onOpen(false)
      return true
    })
    return () => back.remove()
  }, [open, onOpen])
  const go = (key: string) => {
    onOpen(false)
    if (key !== on) goTo(key)
  }
  const [asking, failed] = [says.asking[0], says.failed[0]]
  const more = says.asking.length - 1
  const matters =
    asking !== undefined
      ? { state: 'waiting' as const, text: more > 0 ? `${asking} +${more}` : asking }
      : failed !== undefined
        ? { state: 'error' as const, text: failed }
        : null
  const works = says.working.length === 0 ? null : open ? `${says.working.length} working` : says.working.join(', ')
  const runs = works === null && matters === null && says.commands > 0 ? `${says.commands} ${says.commands === 1 ? 'command' : 'commands'}` : null
  const files = changed?.files ?? null
  const edited = hasChanged(files) ? filesSaid(files) : null
  const about = linked === undefined || linked.pages.length === 0 ? null : linked.pages.length === 1 ? '1 page' : `${linked.pages.length} pages`
  const place = says.of > 1 ? `${says.at} of ${says.of}${open ? ' panels' : ''}` : null
  const rows = open ? stripRows(panels, on, live) : []
  const top = panels.find(({ key }) => key === on)?.top ?? null
  const isGroup = panels.some((panel) => panel.top !== top)
  // What the agent on this page runs is under its session's lines.
  const lastOfTop = rows.findLastIndex((row) => topOf(row) === top)
  let isFirst = true
  return (
    <View style={!live && styles.away}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[
          says.of > 1 && `Panel ${says.at} of ${says.of}`,
          works !== null && `Working: ${says.working.join(', ')}`,
          runs,
          place === null && works === null && runs === null && about,
          place === null && works === null && runs === null && edited,
          matters && `${matters.text}, ${STATE_WORDS[matters.state]}`
        ]
          .filter(Boolean)
          .join('. ')}
        accessibilityState={{ expanded: open }}
        accessibilityLiveRegion={asking === undefined ? 'none' : 'polite'}
        onPress={() => onOpen(!open)}
        style={styles.strip}
      >
        {({ pressed }) => (
          <>
            {/* Always there: Android drops the corners of a ground given only at the press. */}
            <View style={[styles.ground, pressed && styles.pressed]} />
            <View style={styles.words}>
              {place !== null && (
                <Text size="label" numberOfLines={1}>
                  {place}
                </Text>
              )}
              {works !== null && (
                <View style={[styles.word, matters === null && styles.whole, open && styles.kept]}>
                  <StateDot session={WORKING} />
                  <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.shrinks}>
                    {works}
                  </Text>
                </View>
              )}
              {runs !== null && (
                <View style={styles.word}>
                  <Icon name="terminal" size={14} tone="fgMuted" />
                  <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.shrinks}>
                    {runs}
                  </Text>
                </View>
              )}
              {about !== null && place === null && works === null && runs === null && matters === null && (
                <View style={styles.word}>
                  <Icon name="plug" size={14} tone="fgMuted" />
                  <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.shrinks}>
                    {about}
                  </Text>
                </View>
              )}
              {edited !== null && place === null && works === null && runs === null && matters === null && (
                <View style={styles.word}>
                  <Icon name="file" size={14} tone="fgMuted" />
                  <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.shrinks}>
                    {edited}
                  </Text>
                </View>
              )}
              {matters && (
                <View style={[styles.word, styles.matters]}>
                  <StateDot session={matters} />
                  <Text size="label" numberOfLines={1} style={styles.shrinks}>
                    {matters.text}
                  </Text>
                </View>
              )}
            </View>
            <Icon name={open ? 'collapse' : 'expand'} size={16} tone={pressed ? 'fg' : 'fgMuted'} />
          </>
        )}
      </Pressable>
      {open && (
        <ScrollView keyboardShouldPersistTaps="handled" style={{ maxHeight: height * MOST }} contentContainerStyle={styles.lines}>
          {rows.map((row, index) => {
            const under = index === lastOfTop && (
              <>
                {linked && (
                  <LinkedLines
                    pages={linked.pages}
                    onOpen={(page) => {
                      onOpen(false)
                      openLinked(page)
                    }}
                    onMenu={({ link }) => navigation.navigate('LinkMenu', { hostId: host.id, sessionId: linked.sessionId, link: link.id, title: link.title })}
                  />
                )}
                {tasks.map((task) => (
                  <TaskLine key={task.id} task={task} live={live} now={now} onLeave={() => onOpen(false)} />
                ))}
                {changed && files !== null && edited !== null && (
                  <ChangedLine
                    files={files}
                    onPress={() => {
                      onOpen(false)
                      navigation.navigate('ChangedFiles', { hostId: host.id, sessionId: changed.sessionId })
                    }}
                  />
                )}
              </>
            )
            const tree = isGroup && topOf(row) !== null && <View style={styles.tree} />
            if (row.kind === 'finished') {
              return (
                <View key={row.key}>
                  {tree}
                  <Finished panels={row.panels} live={live} now={now} onGo={go} />
                  {under}
                </View>
              )
            }
            const { panel } = row
            const asks = panel.kind === 'session' && panel.key !== on && live && panel.session?.state === 'waiting' ? panel.session : null
            const first = asks !== null && isFirst
            if (first) isFirst = false
            return (
              <View key={row.key}>
                {row.divides && <View style={styles.divider} />}
                {panel.depth > 0 && tree}
                <Line panel={panel} on={panel.key === on} live={live} now={now} onPress={() => go(panel.key)} />
                {asks && (
                  <Asks
                    host={host}
                    session={asks}
                    depth={panel.depth}
                    program={programs.find(({ id }) => id === asks.backend)?.name ?? asks.backend}
                    first={first}
                    over={rows
                      .slice(0, index)
                      .map((each) => each.key)
                      .join()}
                  />
                )}
                {under}
              </View>
            )
          })}
        </ScrollView>
      )}
    </View>
  )
}

const topOf = (row: StripRow) => (row.kind === 'panel' ? row.panel : row.panels[0])?.top ?? null

interface LineProps {
  panel: Panel
  /** It is the page on show. */
  on: boolean
  live: boolean
  now: number
  onPress: () => void
}

/** One page: its mark, its name, and what it is or does. */
function Line({ panel, on, live, now, onPress }: LineProps) {
  const styles = useStyles()
  const session = panel.kind === 'session' ? panel.session : null
  const isCommand = session !== null && session.command !== null
  const says = saysOf(panel, live)
  const time = live && session !== null && session.since !== null ? ago(session.since, now) : null
  const name = nameOf(panel)
  const isTop = panel.kind === 'session' && panel.parent === null
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[name, ...says, time].filter(Boolean).join(', ')}
      accessibilityState={{ selected: on }}
      onPress={onPress}
      style={[styles.line, { paddingLeft: space.xl + panel.depth * INDENT }]}
    >
      {({ pressed }) => (
        <>
          <View style={[styles.chosen, (on || pressed) && styles.pressed]} />
          {on && <View style={styles.viewing} />}
          <View style={styles.lead}>
            {panel.kind !== 'session' ? (
              <Icon name={GLYPHS[panel.kind]} size={control.lead} tone="fgMuted" />
            ) : isCommand ? (
              <Icon name="terminal" size={control.lead} tone={live ? glyphTone(session.state) : 'fgMuted'} />
            ) : (
              <BackendMark backend={session?.backend ?? panel.was?.backend ?? ''} size={control.lead} />
            )}
          </View>
          <Text size="word" mono={isCommand || panel.kind === 'file'} numberOfLines={1} style={styles.name}>
            {name}
          </Text>
          <View style={styles.doing}>
            {live && session !== null && !isCommand && !isTop && <StateDot session={session} />}
            <Facts size="small" tone={live && session?.state === 'waiting' ? 'fg' : 'fgMuted'} facts={says} />
          </View>
          {time !== null && (
            <Text size="small" tone="fgMuted">
              {time}
            </Text>
          )}
          {on ? <Text size="label">Viewing</Text> : <Icon name="chevron" size={16} tone="fgMuted" />}
        </>
      )}
    </Pressable>
  )
}

/** What a page is or does, after its name. */
function saysOf(panel: Panel, live: boolean): readonly string[] {
  if (panel.kind === 'artifact') return [kindOf(panel), `Version ${panel.artifact.version}`]
  // A terminal is called by what runs in it.
  if (panel.kind !== 'session') return [kindOf(panel)]
  const { session, parent, was } = panel
  if (session === null) return was ? ['Session', 'Ended'] : []
  const word = capital(doingOf(session))
  const kind = session.command !== null || parent === null ? kindOf(panel) : null
  if (kind) return live ? [kind, session.state === 'waiting' ? STATE_WORDS.waiting : word] : [kind]
  if (!live) return [kindOf(panel)]
  if (session.state === 'waiting') return [STATE_WORDS.waiting]
  return [(session.state === 'error' ? session.detail : session.state === 'working' ? session.title : null) ?? word]
}

/** The glyph of each page that is not a session's. */
const GLYPHS = { artifact: 'window', file: 'file', terminal: 'terminal', link: 'link' } as const

const capital = (word: string) => `${word.charAt(0).toUpperCase()}${word.slice(1)}`

/** What one that needs the user asks, under its line. A command that can be read whole here is answered here, and the rest on its page. */
function Asks({ host, session, depth, program, first, over }: { host: HostRuntime; session: HostSession; depth: number; program: string; first: boolean; over: string }) {
  const styles = useStyles()
  const { prompt, detail } = session
  const command = commandInRow(prompt)
  const inset = { marginLeft: depth * INDENT }
  if (command === null || !prompt) {
    const asks = prompt ? (wantsLine(prompt) ?? headingOf(prompt, program)) : detail === null ? null : waitsOnLine(detail)
    return (
      asks !== null && (
        <Text size="small" tone="fgMuted" numberOfLines={3} style={[styles.asks, inset]}>
          {asks}
        </Text>
      )
    )
  }
  return (
    <View style={inset}>
      <Text size="small" mono style={styles.asks}>
        {command}
      </Text>
      <RowAnswers host={host} sessionId={session.id} prompt={prompt} first={first} over={over} />
    </View>
  )
}

/** What the agent on this page runs. A command's output is opened, where the host says which file that is. */
function TaskLine({ task, live, now, onLeave }: { task: Task; live: boolean; now: number; onLeave: () => void }) {
  const styles = useStyles()
  const openFile = useOpenFile()
  const open = task.output === null ? undefined : openFile(task.output, true)
  const isCommand = task.kind === 'command'
  const does = live ? capital(taskDoes(task)) : ''
  const time = live ? ago(task.since, now) : null
  const label = [task.name, does, time].filter(Boolean).join(', ')
  const style = [styles.line, { paddingLeft: space.xl + INDENT }]
  const inside = (
    <>
      <View style={styles.lead}>
        {isCommand ? (
          <Icon name="terminal" size={control.lead} tone="fgMuted" />
        ) : (
          <BackendMark backend={task.backend} size={control.lead} />
        )}
      </View>
      <Text size="word" mono={task.isCommandLine} numberOfLines={1} style={styles.name}>
        {task.name}
      </Text>
      <View style={styles.doing}>
        {live && !isCommand && <StateDot session={WORKING} />}
        <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.shrinks}>
          {does}
        </Text>
      </View>
      {time !== null && (
        <Text size="small" tone="fgMuted">
          {time}
        </Text>
      )}
    </>
  )
  if (!open) {
    return (
      <View accessible accessibilityLabel={label} style={style}>
        {inside}
      </View>
    )
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={() => {
        onLeave()
        open()
      }}
      style={style}
    >
      {({ pressed }) => (
        <>
          <View style={[styles.chosen, pressed && styles.pressed]} />
          {inside}
          <Icon name="chevron" size={16} tone="fgMuted" />
        </>
      )}
    </Pressable>
  )
}

interface LinkedLinesProps {
  pages: readonly LinkedPage[]
  onOpen: (page: LinkedPage) => void
  onMenu: (page: LinkedPage) => void
}

/** The plugin pages the session of this page and those below it are about. After the first ones, one line shows the rest. */
function LinkedLines({ pages, onOpen, onMenu }: LinkedLinesProps) {
  const styles = useStyles()
  const [all, setAll] = useState(false)
  const more = pages.length - LISTED
  const line = [styles.line, { paddingLeft: space.xl + INDENT }]
  return (
    <>
      {(all ? pages : pages.slice(0, LISTED)).map((page) => {
        const { id, title, note, child } = page.link
        return (
          <Pressable
            key={id}
            accessibilityRole="button"
            accessibilityLabel={[title, note, child].filter(Boolean).join(', ')}
            accessibilityActions={[{ name: 'longpress', label: 'Open the page’s menu' }]}
            onAccessibilityAction={() => onMenu(page)}
            onPress={() => onOpen(page)}
            onLongPress={() => {
              if (Platform.OS === 'android') Vibration.vibrate(TAP)
              onMenu(page)
            }}
            style={line}
          >
            {({ pressed }) => (
              <>
                <View style={[styles.chosen, pressed && styles.pressed]} />
                <View style={styles.lead}>
                  <PluginIcon icon={page.icon} />
                </View>
                <Text size="word" numberOfLines={1} style={styles.name}>
                  {title}
                </Text>
                <View style={styles.doing}>
                  <Facts size="small" facts={[note ?? null, child ?? null]} />
                </View>
                <Icon name="chevron" size={16} tone="fgMuted" />
              </>
            )}
          </Pressable>
        )
      })}
      {!all && more > 0 && (
        <Pressable accessibilityRole="button" onPress={() => setAll(true)} style={line}>
          {({ pressed }) => (
            <>
              <View style={[styles.chosen, pressed && styles.pressed]} />
              <View style={styles.lead}>
                <Icon name="chevron" size={16} tone="fgMuted" />
              </View>
              <Text size="secondary" tone="fgMuted">
                {`Show ${more} more`}
              </Text>
            </>
          )}
        </Pressable>
      )}
    </>
  )
}

/** The files the session of this page and those below it changed. */
function ChangedLine({ files, onPress }: { files: ChangedFiles; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable accessibilityRole="button" accessibilityLabel={filesSaid(files)} onPress={onPress} style={[styles.line, { paddingLeft: space.xl + INDENT }]}>
      {({ pressed }) => (
        <>
          <View style={[styles.chosen, pressed && styles.pressed]} />
          <View style={styles.lead}>
            <Icon name="file" size={control.lead} tone="fgMuted" />
          </View>
          <Text size="word" numberOfLines={1} style={styles.changed}>
            {filesSaid(files)}
          </Text>
          <Icon name="chevron" size={16} tone="fgMuted" />
        </>
      )}
    </Pressable>
  )
}

/** The number only where it is of all of them. */
const filesSaid = ({ files, whole, unread }: ChangedFiles): string => (!whole || unread > 0 ? 'Changed files' : files.length === 1 ? '1 changed file' : `${files.length} changed files`)

interface FinishedProps {
  panels: readonly SessionPanel[]
  live: boolean
  now: number
  onGo: (key: string) => void
}

/** The children that are done, in one line until it is pressed. */
function Finished({ panels, live, now, onGo }: FinishedProps) {
  const styles = useStyles()
  const [open, setOpen] = useState(false)
  return (
    <>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen(!open)}
        style={[styles.line, { paddingLeft: space.xl + INDENT }]}
      >
        {({ pressed }) => (
          <>
            <View style={[styles.chosen, pressed && styles.pressed]} />
            <View style={styles.lead}>
              <Icon name={open ? 'collapse' : 'chevron'} size={16} tone="fgMuted" />
            </View>
            <Text size="secondary" tone="fgMuted">
              {`${panels.length} finished`}
            </Text>
            <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.names}>
              {panels.map(nameOf).join(', ')}
            </Text>
          </>
        )}
      </Pressable>
      {open &&
        panels.map((panel) => <Line key={panel.key} panel={panel} on={false} live={live} now={now} onPress={() => onGo(panel.key)} />)}
    </>
  )
}

/** The foot of a page that has nothing there but the strip. */
export function StripFoot({ strip, showing }: { strip: Strip; showing: boolean }) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  if (!hasStrip(strip.panels, strip.tasks, strip.changed?.files, strip.linked?.pages)) return null
  return (
    <Pinned>
      <OnSheet value={true}>
        <View style={[styles.sheet, { paddingBottom: bottom }]}>
          <StripOver strip={strip} showing={showing} />
        </View>
      </OnSheet>
    </Pinned>
  )
}

/** How much further in a child's line begins. */
const INDENT = 20
/** From the sheet's edge to the ground of the line on show. */
const INSET = 10

const useStyles = makeStyles(({ colors, fills }) => ({
  sheet: { backgroundColor: colors.surface, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  // What is not live never looks live.
  away: { opacity: 0.5 },
  strip: {
    height: control.strip,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingLeft: space.xl,
    paddingRight: 18
  },
  ground: {
    position: 'absolute',
    top: 0,
    bottom: 0,
    left: 0,
    right: 0,
    borderTopLeftRadius: radius.sheet,
    borderTopRightRadius: radius.sheet,
    backgroundColor: fills.plain,
    opacity: 0
  },
  pressed: { opacity: 1 },
  words: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: space.md },
  word: { flexShrink: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 6 },
  // Who needs the user gives way last.
  matters: { flexShrink: 0, maxWidth: '55%' },
  whole: { flex: 1 },
  kept: { flexShrink: 0 },
  shrinks: { flexShrink: 1, minWidth: 0 },
  lines: { paddingBottom: space.sm },
  line: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingRight: space.xl },
  // Between two sessions of a group.
  divider: { height: 1, marginVertical: space.xs, marginHorizontal: INSET, backgroundColor: colors.border },
  // Down from the mark of the session they stand under.
  tree: { position: 'absolute', top: 0, bottom: 0, left: space.xl + control.lead / 2, width: 1, backgroundColor: colors.border },
  chosen: {
    position: 'absolute',
    top: 0,
    bottom: 0,
    left: INSET,
    right: INSET,
    borderRadius: radius.island,
    backgroundColor: fills.plain,
    opacity: 0
  },
  viewing: { position: 'absolute', top: space.md, bottom: space.md, left: INSET, width: 3, borderRadius: radius.pill, backgroundColor: colors.fg },
  lead: { width: control.lead, alignItems: 'center' },
  name: { maxWidth: '55%', flexShrink: 0 },
  changed: { flex: 1, minWidth: 0 },
  names: { flex: 1, minWidth: 0, textAlign: 'right' },
  doing: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 6 },
  asks: { marginLeft: space.xl + control.lead + control.leadGap, marginRight: space.xl, paddingBottom: space.xs }
}))
