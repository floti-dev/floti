import { useEffect, useMemo, useState } from 'react'
import { BackHandler, Keyboard, Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import type { BackgroundTask } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { waitsOnLine } from '../../../core/src/attention/waits'
import { OnSheet } from '../components/ground'
import { BackendMark, Icon } from '../components/Icon'
import { glyphTone, SessionMark, StateDot } from '../components/Marks'
import { RowAnswers } from '../components/RowAnswers'
import { Text } from '../components/Text'
import { useHostState, useNow, useStore } from '../hosts'
import { commandInRow } from '../hosts/asking'
import { ago, isLive } from '../hosts/home'
import { useOpenInFamily } from '../navigation/family'
import type { HostRuntime, HostSession } from '../runtime/types'
import { control, makeStyles, radius, space } from '../theme'
import { type Agents as Beside, agentsOf, countOf, doingOf, mattersOf, type Task, taskDoes, tasksOf } from './agents'
import { headingOf, wantsLine } from './prompt'

/** How often the times are told again, in ms. */
const TICK = 15_000

/** A subagent's state: one is told of only while it works. */
const WORKING = { state: 'working' } as const

/** The most of the screen's height that the unfolded lines take. */
const MOST = 0.55

/** Who runs beside a session, or null where there is nobody. Its page asks once: only who saw it running knows who was over it. */
export function useAgents(host: HostRuntime, sessionId: number): Beside | null {
  const { list } = useStore(host.sessions)
  // The last list it was in says who is over it once it has ended.
  const [known, setKnown] = useState(list)
  const isNewer = list !== known && list.some(({ id }) => id === sessionId)
  if (isNewer) setKnown(list)
  const last = isNewer ? list : known
  const tasks = useTasks(host, sessionId)
  return useMemo(() => {
    // Nothing runs on once the session is not in the list. While the host is away, the list is its last.
    const session = list.find(({ id }) => id === sessionId)
    return agentsOf(list, sessionId, last, tasksOf(tasks, session, host.ahead()))
  }, [host, list, sessionId, last, tasks])
}

/** What the session's agent runs in the background, followed while its page is there. Null where the host does not tell. */
function useTasks(host: HostRuntime, sessionId: number): readonly BackgroundTask[] | null {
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
  return tasks
}

interface AgentsProps {
  host: HostRuntime
  agents: Beside | null
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
}

/** A session's agents over its message box. It is nothing where there are none. */
export function Agents({ host, agents, showing }: AgentsProps) {
  const [open, setOpen] = useState(false)
  if (!agents) return null
  return (
    <AgentsLine
      host={host}
      agents={agents}
      open={open && showing}
      onOpen={(open) => {
        // They have no room over a keyboard.
        if (open) Keyboard.dismiss()
        setOpen(open)
      }}
    />
  )
}

/** The agents of a session that has ended, which has no message box for them to be over. */
export function AgentsSheet(props: AgentsProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  return (
    <OnSheet value={true}>
      <View style={[styles.sheet, { paddingBottom: bottom }]}>
        <Agents {...props} />
      </View>
    </OnSheet>
  )
}

interface AgentsLineProps {
  host: HostRuntime
  agents: Beside
  /** Whether it is unfolded. */
  open: boolean
  onOpen: (open: boolean) => void
}

/**
 * The parent, the children and the commands of a session, and what its own
 * agent runs in the background, on the top edge of the sheet at its foot.
 * Folded it is one line, about the one that matters most; unfolded each has its
 * own, and what one asks can be answered there.
 */
export function AgentsLine({ host, agents, open, onOpen }: AgentsLineProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const now = useNow(TICK)
  const state = useHostState(host)
  const live = isLive({ state: useStore(host.state), sessions: useStore(host.sessions) })
  const openSession = useOpenInFamily(host)
  const { one, task, name, says } = open ? countOf(agents, live) : mattersOf(agents, live)
  const since = (one ?? task)?.since ?? null
  const time = live && since !== null ? ago(since, now) : null
  const programs = state?.state === 'online' ? state.welcome.backends : []
  useEffect(() => {
    if (!open) return
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      onOpen(false)
      return true
    })
    return () => back.remove()
  }, [open, onOpen])
  const goTo = (id: number) => {
    onOpen(false)
    openSession(id)
  }
  return (
    <View style={!live && styles.away}>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[name, says, time].filter(Boolean).join(', ')}
        accessibilityState={{ expanded: open }}
        accessibilityLiveRegion={one?.state === 'waiting' ? 'polite' : 'none'}
        onPress={() => onOpen(!open)}
        style={styles.strip}
      >
        {({ pressed }) => (
          <>
            {/* Always there: Android drops the corners of a ground given only at the press. */}
            <View style={[styles.ground, pressed && styles.pressed]} />
            {one && live && <SessionMark session={one} />}
            {task?.kind === 'agent' && live && <StateDot session={WORKING} />}
            <View style={styles.words}>
              <Text size="secondary" mono={one ? one.command !== null : task?.isCommandLine === true} numberOfLines={1} style={styles.strong}>
                {name}
              </Text>
              {says !== '' && (
                <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.says}>
                  {says}
                </Text>
              )}
            </View>
            {time !== null && (
              <Text size="secondary" tone={pressed ? 'fgMuted' : 'fgSubtle'}>
                {time}
              </Text>
            )}
            <Icon name={open ? 'collapse' : 'expand'} size={16} tone={pressed ? 'fgMuted' : 'fgSubtle'} />
          </>
        )}
      </Pressable>
      {open && (
        <ScrollView keyboardShouldPersistTaps="handled" style={{ maxHeight: height * MOST }} contentContainerStyle={styles.lines}>
          {agents.asking.map((session, index) => (
            <Asking
              key={session.id}
              host={host}
              session={session}
              program={programs.find(({ id }) => id === session.backend)?.name ?? session.backend}
              live={live}
              now={now}
              first={index === 0}
              over={agents.asking
                .slice(0, index)
                .map(({ id }) => id)
                .join()}
              onPress={() => goTo(session.id)}
            />
          ))}
          {agents.others.map((session) => (
            <Line key={session.id} session={session} live={live} now={now} onPress={() => goTo(session.id)} />
          ))}
          {agents.tasks.map((task) => (
            <TaskLine key={task.id} task={task} live={live} now={now} />
          ))}
          {agents.idle.length > 0 && <Idle sessions={agents.idle} live={live} now={now} onOpen={goTo} />}
        </ScrollView>
      )}
    </View>
  )
}

interface LineProps {
  session: HostSession
  live: boolean
  now: number
  onPress: () => void
}

/** One that needs nothing of the user: its name, and what it is doing. */
function Line({ session, live, now, onPress }: LineProps) {
  const styles = useStyles()
  const isCommand = session.command !== null
  const doing = session.state === 'error' ? session.detail : isCommand ? null : session.title
  const time = live && session.since !== null ? ago(session.since, now) : null
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[session.name, live && doingOf(session), doing, time].filter(Boolean).join(', ')}
      onPress={onPress}
      style={({ pressed }) => [styles.line, pressed && styles.filled]}
    >
      {({ pressed }) => (
        <>
          <Mark session={session} live={live} />
          <Text size="word" mono={isCommand} numberOfLines={1} style={styles.name}>
            {session.name}
          </Text>
          <View style={styles.doing}>
            {live && !isCommand && <StateDot session={session} />}
            <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.says}>
              {doing ?? (live ? doingOf(session) : '')}
            </Text>
          </View>
          {time !== null && (
            <Text size="small" tone={pressed ? 'fgMuted' : 'fgSubtle'}>
              {time}
            </Text>
          )}
        </>
      )}
    </Pressable>
  )
}

/** What the session's own agent runs. There is nothing of it to open. */
function TaskLine({ task, live, now }: Pick<LineProps, 'live' | 'now'> & { task: Task }) {
  const styles = useStyles()
  const isCommand = task.kind === 'command'
  const does = live ? taskDoes(task) : ''
  const time = live ? ago(task.since, now) : null
  return (
    <View accessible accessibilityLabel={[task.name, does, time].filter(Boolean).join(', ')} style={styles.line}>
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
        <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.says}>
          {does}
        </Text>
      </View>
      {time !== null && (
        <Text size="small" tone="fgSubtle">
          {time}
        </Text>
      )}
    </View>
  )
}

interface AskingProps extends LineProps {
  host: HostRuntime
  /** What its program is called. */
  program: string
  first: boolean
  /** Those that stand over it. */
  over: string
}

/** One that needs the user, with what it asks. A command that can be read whole here is answered here, and the rest in its session. */
function Asking({ host, session, program, live, now, first, over, onPress }: AskingProps) {
  const styles = useStyles()
  const { prompt, detail, since } = session
  const command = live ? commandInRow(prompt) : null
  const asks = prompt
    ? command === null
      ? (wantsLine(prompt) ?? headingOf(prompt, program))
      : prompt.description || headingOf(prompt, program)
    : detail === null
      ? 'Needs you'
      : waitsOnLine(detail)
  const time = live && since !== null ? ago(since, now) : null
  return (
    <View>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={[session.name, live && doingOf(session), asks, command, time].filter(Boolean).join(', ')}
        onPress={onPress}
        style={({ pressed }) => [styles.asking, pressed && styles.filled]}
      >
        {({ pressed }) => (
          <>
            <View style={styles.head}>
              <Mark session={session} live={live} />
              <Text size="word" numberOfLines={1} style={styles.whole}>
                {session.name}
              </Text>
              {time !== null && (
                <Text size="small" tone={pressed ? 'fgMuted' : 'fgSubtle'}>
                  {time}
                </Text>
              )}
            </View>
            <View style={styles.question}>
              {live && session.command === null && <StateDot session={session} />}
              <Text size="secondary" numberOfLines={3} style={styles.says}>
                {asks}
              </Text>
            </View>
            {command !== null && (
              <Text size="small" tone="fgMuted" mono style={styles.command}>
                {command}
              </Text>
            )}
          </>
        )}
      </Pressable>
      {/* Beside what opens it and not in it, for a screen reader to find them. */}
      {command !== null && prompt && (
        <View style={styles.answers}>
          <RowAnswers host={host} sessionId={session.id} prompt={prompt} first={first} over={over} />
        </View>
      )}
    </View>
  )
}

interface IdleProps {
  sessions: readonly HostSession[]
  live: boolean
  now: number
  onOpen: (sessionId: number) => void
}

/** Those that are done, in one line until it is pressed. */
function Idle({ sessions, live, now, onOpen }: IdleProps) {
  const styles = useStyles()
  const [open, setOpen] = useState(false)
  return (
    <>
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen(!open)}
        style={({ pressed }) => [styles.line, pressed && styles.filled]}
      >
        <View style={styles.lead}>{live && <StateDot session={{ state: 'idle' }} />}</View>
        <Text size="secondary" tone="fgMuted" style={styles.whole}>
          {`${sessions.length} idle`}
        </Text>
        <Icon name={open ? 'collapse' : 'chevron'} size={16} tone="fgSubtle" />
      </Pressable>
      {open &&
        sessions.map((session) => (
          <Line key={session.id} session={session} live={live} now={now} onPress={() => onOpen(session.id)} />
        ))}
    </>
  )
}

function Mark({ session, live }: Pick<LineProps, 'session' | 'live'>) {
  const styles = useStyles()
  return (
    <View style={styles.lead}>
      {session.command === null ? (
        <BackendMark backend={session.backend} size={control.lead} />
      ) : (
        <Icon name="terminal" size={control.lead} tone={live ? glyphTone(session.state) : 'fgMuted'} />
      )}
    </View>
  )
}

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
  words: { flex: 1, minWidth: 0, flexDirection: 'row', gap: 6 },
  strong: { flexShrink: 1, fontWeight: 500 },
  says: { flexShrink: 1, minWidth: 0 },
  lines: { paddingBottom: space.sm },
  line: {
    minHeight: control.touch,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingHorizontal: space.xl
  },
  filled: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  // What they do begins at one place in every line, but after a long name.
  name: { minWidth: '30%', maxWidth: '60%' },
  whole: { flex: 1, minWidth: 0 },
  doing: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 6 },
  asking: { gap: 5, paddingTop: space.xs, paddingBottom: space.sm, paddingHorizontal: space.xl },
  head: { minHeight: 28, flexDirection: 'row', alignItems: 'center', gap: control.leadGap },
  question: { flexDirection: 'row', alignItems: 'center', gap: 6, marginLeft: control.lead + control.leadGap },
  command: { marginLeft: control.lead + control.leadGap },
  // The answers of a row stand under its name. On the sheet they are as wide as its other buttons.
  answers: { marginLeft: space.lg - (space.xl + control.lead + control.leadGap), marginRight: space.lg - space.xl }
}))
