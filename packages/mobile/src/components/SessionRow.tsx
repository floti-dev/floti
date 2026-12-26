import { memo } from 'react'
import { Keyboard, Platform, Pressable, Vibration, View } from 'react-native'
import { waitsOnLine } from '../../../core/src/attention/waits'
import { ago, folderName, type HomeRow } from '../hosts/home'
import type { HostSession } from '../runtime/types'
import { useHost } from '../hosts'
import { commandInRow } from '../hosts/asking'
import { headingOf, wantsLine } from '../session/prompt'
import { control, makeStyles, space, type } from '../theme'
import { BackendMark, Icon } from './Icon'
import { StateDot } from './Marks'
import { RowAnswers } from './RowAnswers'
import { Text } from './Text'
import { useAppNavigation } from '../navigation/types'

interface SessionRowProps {
  row: HomeRow
  /** What its program is called. */
  backend: string
  now: number
  /** Beside sessions of other hosts, it names its own. */
  namesHost?: boolean
  /** What stands over it, where it may be answered in its row, and whether it is the first that may. */
  over?: string
  first?: boolean
}

/** How long the phone vibrates when a held row is taken, in milliseconds: a light tap. */
export const TAP = 12

/** One session: what it is, where, and what it is doing. A tap opens it, and holding it opens its menu. */
export const SessionRow = memo(function SessionRow({ row, backend, now, namesHost = false, over, first = false }: SessionRowProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { host, session, live, child, startedBy } = row
  const small = child !== false
  const isCommand = session.command !== null
  const place = [folderName(session.folder), session.branch].filter((part) => part !== null).join(' · ')
  const wants = session.prompt ? wantsLine(session.prompt) : null
  const waitsOn = session.detail !== null && session.state === 'waiting' ? waitsOnLine(session.detail) : session.detail
  const detail = wants ?? waitsOn
  const doing = live ? doingOf(session, now) : 'as it was'
  const runtime = useHost(host.id)
  const command = over !== undefined && live ? commandInRow(session.prompt) : null
  const openMenu = () => navigation.navigate('SessionMenu', { hostId: host.id, sessionId: session.id })
  const line = (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[session.name, session.title, backend, host.name, spoken(session), doing, detail]
        .filter(Boolean)
        .join(', ')}
      accessibilityActions={[{ name: 'longpress', label: 'Open the session’s menu' }]}
      onAccessibilityAction={openMenu}
      onPress={() => {
        // The search's keyboard would stay up, and type into what opens.
        Keyboard.dismiss()
        navigation.navigate('Session', { hostId: host.id, sessionId: session.id })
      }}
      onLongPress={() => {
        // An iPhone's own takes no length, and is far more than a tap.
        if (Platform.OS === 'android') Vibration.vibrate(TAP)
        openMenu()
      }}
      style={({ pressed }) => [
        styles.row,
        small && styles.child,
        !live && styles.away,
        pressed && styles.pressed
      ]}
    >
      {({ pressed }) => (
        <>
          <View style={styles.lead}>
            <View style={styles.mark}>
              {isCommand ? (
                <Icon name="terminal" size={small ? 16 : 18} tone="fgMuted" />
              ) : (
                <BackendMark backend={session.backend} size={small ? 16 : 18} />
              )}
            </View>
            {!small && (
              <View style={styles.state}>
                <StateDot session={session} />
              </View>
            )}
          </View>
          <View style={styles.text}>
            <View style={styles.names}>
              <Text size={small ? 'body' : 'strong'} mono={isCommand} numberOfLines={1} style={styles.name}>
                {session.name}
              </Text>
              {session.title !== null && (
                <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.title}>
                  {session.title}
                </Text>
              )}
            </View>
            {!small && (
              <View style={styles.where}>
                <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.place}>
                  {startedBy === null ? place : `for ${startedBy}`}
                </Text>
                {namesHost && (
                  <Text size="small" tone={pressed ? 'fgMuted' : 'fgSubtle'} numberOfLines={1} style={styles.host}>
                    {host.name}
                  </Text>
                )}
              </View>
            )}
            {command !== null && session.prompt && (
              <View style={styles.asked}>
                <Text size="secondary" tone="fgMuted" numberOfLines={2}>
                  {session.prompt.description || headingOf(session.prompt, backend)}
                </Text>
                <Text size="small" mono>
                  {command}
                </Text>
              </View>
            )}
            {command === null && detail !== null && (
              <Text size="small" tone={session.state === 'error' ? 'danger' : 'fg'} numberOfLines={2}>
                {detail}
              </Text>
            )}
          </View>
          {live && (
            <View style={styles.doing}>
              {small && <StateDot session={session} />}
              <Text size="small" tone={pressed ? 'fgMuted' : 'fgSubtle'}>
                {doing}
              </Text>
            </View>
          )}
        </>
      )}
    </Pressable>
  )
  if (command === null || !session.prompt || over === undefined || !runtime) return line
  return (
    <View>
      {line}
      {/* Beside the row and not in it, for a screen reader to find them. */}
      <RowAnswers host={runtime} sessionId={session.id} prompt={session.prompt} first={first} over={over} />
    </View>
  )
})

/** What is at the row's right: the time in a state, or the state where the time says nothing. */
function doingOf(session: HostSession, now: number): string {
  if (session.state === 'unknown') return 'running'
  if (session.state === 'error') return 'error'
  const time = session.since === null ? null : ago(session.since, now)
  if (session.state === 'idle') return time === null || time === 'now' ? 'idle' : `idle ${time}`
  return time ?? (session.state === 'waiting' ? 'waiting' : 'working')
}

function spoken({ state }: HostSession): string {
  return state === 'waiting' ? 'needs you' : state === 'unknown' ? 'running' : state
}

const useStyles = makeStyles(({ fills }) => ({
  row: { flexDirection: 'row', gap: control.leadGap, paddingHorizontal: space.xl, paddingVertical: space.sm },
  // Its mark stands where the name over it begins.
  child: { minHeight: control.touch, paddingLeft: space.xl + control.lead + control.leadGap, paddingVertical: 11 },
  away: { opacity: 0.5 },
  pressed: { backgroundColor: fills.plain },
  // Each mark is as high as the line it stands before.
  lead: { width: control.lead, alignItems: 'center' },
  mark: { height: type.strong.lineHeight, justifyContent: 'center' },
  state: { height: type.small.lineHeight, justifyContent: 'center' },
  text: { flex: 1, minWidth: 0 },
  names: { flexDirection: 'row', alignItems: 'baseline', gap: space.sm },
  name: { flexShrink: 1 },
  title: { flex: 1, minWidth: 0 },
  where: { flexDirection: 'row', gap: 9 },
  place: { flexShrink: 1 },
  // A long folder is cut before the computer's name is.
  host: { flexShrink: 0, maxWidth: '60%' },
  asked: { gap: 5, paddingTop: space.sm },
  doing: { height: type.strong.lineHeight, flexDirection: 'row', alignItems: 'center', gap: 6 }
}))
