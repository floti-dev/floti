import { memo } from 'react'
import { Platform, Pressable, Vibration, View } from 'react-native'
import { waitsOnLine } from '../../../core/src/attention/waits'
import { ago, folderName, type HomeRow } from '../hosts/home'
import type { HostSession } from '../runtime/types'
import { wantsLine } from '../session/prompt'
import { makeStyles, radius, space } from '../theme'
import { BackendMark, Icon } from './Icon'
import { STATE_TONES } from './Marks'
import { Text } from './Text'
import { useAppNavigation } from '../navigation/types'

interface SessionRowProps {
  row: HomeRow
  /** What its program is called. */
  backend: string
  now: number
  /** Beside sessions of other hosts, it names its own. */
  namesHost?: boolean
}

/** How long the phone vibrates when a held row is taken, in milliseconds: a light tap. */
const TAP = 12

/** One session: what it is, where, and what it is doing. A tap opens it, and holding it opens its menu. */
export const SessionRow = memo(function SessionRow({ row, backend, now, namesHost = false }: SessionRowProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { host, session, live, child, startedBy } = row
  const small = child !== false
  const isCommand = session.command !== null
  const dot = STATE_TONES[session.state]
  const place = [folderName(session.folder), session.branch].filter((part) => part !== null).join(' · ')
  const wants = session.prompt ? wantsLine(session.prompt) : null
  const waitsOn = session.detail !== null && session.state === 'waiting' ? waitsOnLine(session.detail) : session.detail
  const detail = wants ?? waitsOn
  const doing = live ? doingOf(session, now) : 'as it was'
  const openMenu = () => navigation.navigate('SessionMenu', { hostId: host.id, sessionId: session.id })
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[session.name, session.title, backend, host.name, spoken(session), doing, detail]
        .filter(Boolean)
        .join(', ')}
      accessibilityActions={[{ name: 'longpress', label: 'Open the session’s menu' }]}
      onAccessibilityAction={openMenu}
      onPress={() => navigation.navigate('Session', { hostId: host.id, sessionId: session.id })}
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
      {small && (
        <>
          <View style={[styles.guide, child === 'last' ? styles.guideEnd : styles.guideOn]} />
          <View style={styles.elbow} />
        </>
      )}
      <View style={[styles.lead, small && styles.leadSmall]}>
        {isCommand ? (
          <Icon name="terminal" size={small ? 14 : 16} tone="fgMuted" />
        ) : (
          <BackendMark backend={session.backend} size={small ? 14 : 16} />
        )}
        {dot && <View style={[styles.dot, styles[session.state]]} />}
      </View>
      <View style={styles.text}>
        <View style={styles.names}>
          <Text size={small ? 'secondary' : 'strong'} mono={isCommand} numberOfLines={1} style={styles.name}>
            {session.name}
          </Text>
          {session.title !== null && (
            <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.title}>
              {session.title}
            </Text>
          )}
        </View>
        {!small && (
          <Text size="meta" tone="fgSubtle" numberOfLines={1}>
            {namesHost && `${host.name} · `}
            {startedBy === null ? (
              <Text size="meta" tone="fgSubtle" mono>
                {place}
              </Text>
            ) : (
              `for ${startedBy}`
            )}
          </Text>
        )}
        {detail !== null && (
          <Text size="small" tone={session.state === 'error' ? 'danger' : 'warn'} numberOfLines={2}>
            {detail}
          </Text>
        )}
      </View>
      {live && (
        <Text size="meta" tone={session.state === 'working' ? 'accentText' : 'fgSubtle'} style={styles.doing}>
          {doing}
        </Text>
      )}
    </Pressable>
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

const useStyles = makeStyles(({ colors }) => ({
  row: {
    minHeight: 64,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: 14,
    paddingVertical: 11
  },
  child: { minHeight: 54, paddingLeft: 50 },
  away: { opacity: 0.5 },
  pressed: { backgroundColor: colors.hover },
  guide: { position: 'absolute', left: 31, top: 0, width: 1, backgroundColor: colors.borderStrong },
  guideOn: { bottom: 0 },
  guideEnd: { bottom: '50%' },
  elbow: { position: 'absolute', left: 31, top: '50%', width: 11, height: 1, backgroundColor: colors.borderStrong },
  lead: {
    width: 34,
    height: 34,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  },
  leadSmall: { width: 28, height: 28 },
  dot: {
    position: 'absolute',
    right: -3,
    bottom: -3,
    width: 10,
    height: 10,
    borderRadius: 5,
    borderWidth: 2,
    borderColor: colors.surface
  },
  working: { backgroundColor: colors.accent },
  waiting: { backgroundColor: colors.warn },
  idle: { backgroundColor: colors.success },
  error: { backgroundColor: colors.danger },
  unknown: {},
  text: { flex: 1, minWidth: 0 },
  names: { flexDirection: 'row', alignItems: 'baseline', gap: space.sm },
  name: { flexShrink: 1 },
  title: { flex: 1, minWidth: 0 },
  doing: { alignSelf: 'flex-start', marginTop: 3 }
}))
