import { use } from 'react'
import { Pressable, View } from 'react-native'
import { BackendMark, Icon } from '../../components/Icon'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { isLive } from '../../hosts/home'
import { PicturesContext } from '../../pictures/context'
import type { HostRuntime, HostSession } from '../../runtime/types'
import { control, makeStyles, radius } from '../../theme'
import { startedAs } from '../agents'
import { type GoTo, GoToContext } from '../goTo'
import { sessionKey } from '../panels'

/** How far a press reaches past the text at each side, as on the chat's other lines. */
const REACH = 10

interface StartedChildProps {
  /** The name it was started with. */
  name: string
  /** What the line says before its name, where it has a line of its own in the chat. */
  says?: string
}

/** A child session that the agent of this chat started, which a press goes to while it has a page. */
export function StartedChild(props: StartedChildProps) {
  const chat = use(PicturesContext)
  const goTo = use(GoToContext)
  // A conversation that is only read has no pages beside it.
  if (!chat || !goTo) return <Line {...props} child={null} live={false} />
  return <Child {...props} host={chat.host} sessionId={chat.sessionId} goTo={goTo} />
}

export function StartedChildren({ names }: { names: readonly string[] }) {
  const styles = useStyles()
  return (
    <View style={styles.under}>
      {names.map((name) => (
        <StartedChild key={name} name={name} />
      ))}
    </View>
  )
}

function Child({ host, sessionId, goTo, ...props }: StartedChildProps & { host: HostRuntime; sessionId: number; goTo: GoTo }) {
  const sessions = useStore(host.sessions)
  const live = isLive({ state: useStore(host.state), sessions })
  const child = startedAs(sessions.list, sessionId, props.name)
  return <Line {...props} child={child} live={live} onPress={child ? () => goTo(sessionKey(child.id)) : undefined} />
}

interface LineProps extends StartedChildProps {
  child: HostSession | null
  /** Whether what it does is known as it is now. */
  live: boolean
  /** Absent where there is no page to go to. */
  onPress?: (() => void) | undefined
}

function Line({ name, says, child, live, onPress }: LineProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole={onPress ? 'button' : 'text'}
      accessibilityLabel={[says, name].filter(Boolean).join(' ')}
      disabled={!onPress}
      onPress={onPress}
      style={styles.line}
    >
      {({ pressed }) => (
        <>
          <View style={[styles.ground, pressed && styles.pressed]} />
          <View style={styles.lead}>
            {says === undefined && child ? <BackendMark backend={child.backend} size={16} /> : <Icon name="children" size={16} tone="fgSubtle" />}
          </View>
          {says !== undefined && (
            <Text size="secondary" tone="fgMuted">
              {says}
            </Text>
          )}
          <Text size="secondary" tone={child ? 'fg' : 'fgMuted'} numberOfLines={1} style={styles.name}>
            {name}
          </Text>
          {live && child && <StateDot session={child} />}
          <View style={styles.room} />
          {onPress && <Icon name="chevron" size={16} tone={pressed ? 'fgMuted' : 'fgSubtle'} />}
        </>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  under: { marginLeft: control.lead + control.leadGap },
  line: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: 5 },
  // Always there: Android drops the corners of a ground given only at the press.
  ground: {
    position: 'absolute',
    top: 0,
    bottom: 0,
    left: -REACH,
    right: -REACH,
    borderRadius: radius.key,
    backgroundColor: fills.plain,
    opacity: 0
  },
  pressed: { opacity: 1 },
  lead: { width: control.lead, alignItems: 'center', marginRight: control.leadGap - 5 },
  name: { flexShrink: 1, minWidth: 0, fontWeight: 500 },
  room: { flex: 1 }
}))
