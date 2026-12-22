import { useState } from 'react'
import { Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { Button } from '../components/Button'
import { BackendMark, Icon } from '../components/Icon'
import { Fact, Island } from '../components/Island'
import { STATE_TONES, STATE_WORDS } from '../components/Marks'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostSession, useHostState, useStore } from '../hosts'
import { type Ending, endingOf, listed } from '../launch/ending'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import type { Host, HostRuntime, HostSession } from '../runtime/types'
import { makeStyles, radius, space, TOUCH } from '../theme'

/** What can be done with a session, from its page. */
export function SessionMenuSheet({ navigation, route }: PageProps<'SessionMenu'>) {
  const { hostId, sessionId } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const now = useHostSession(runtime, sessionId)
  // It stays while the sheet closes over a session that is gone.
  const [session] = useState(now)
  const [asking, setAsking] = useState(false)
  const close = () => navigation.goBack()
  if (!runtime || !host || !session) {
    return (
      <Sheet title="This session has ended">
        <Button label="Close" onPress={close} />
      </Sheet>
    )
  }
  if (asking) {
    return (
      <EndSession
        runtime={runtime}
        host={host}
        session={session}
        gone={now === null}
        onCancel={close}
        // The sheet and the session's page both go, unless the user closed the sheet meanwhile.
        onEnded={() => {
          if (navigation.isFocused()) navigation.pop(2)
        }}
      />
    )
  }
  return <Menu runtime={runtime} host={host} session={now ?? session} gone={now === null} onEnd={() => setAsking(true)} />
}

interface MenuProps {
  runtime: HostRuntime
  host: Host
  session: HostSession
  gone: boolean
  onEnd: () => void
}

function Menu({ runtime, host, session, gone, onEnd }: MenuProps) {
  const styles = useStyles()
  const state = useHostState(runtime)
  const away = state && whyAway(state, host)
  const off = gone || away !== null
  return (
    <Sheet title={session.name}>
      <Island>
        <Fact label="Host" value={host.name} />
        <Fact label="Folder" value={session.folder} />
        {session.branch !== null && <Fact label="Branch" value={session.branch} />}
      </Island>
      <View>
        <Pressable
          accessibilityRole="button"
          accessibilityState={{ disabled: off }}
          disabled={off}
          onPress={onEnd}
          style={({ pressed }) => [styles.act, off && styles.off, pressed && styles.pressed]}
        >
          <Icon name="stop" tone="danger" />
          <Text tone="danger">End session</Text>
        </Pressable>
        {off && (
          <Text size="small" tone="fgMuted" style={styles.why}>
            {away ?? 'This session has ended.'}
          </Text>
        )}
      </View>
    </Sheet>
  )
}

interface EndSessionProps extends Omit<MenuProps, 'onEnd'> {
  onCancel: () => void
  onEnded: () => void
}

/** Asks before a session ends, naming those that end with it. */
function EndSession({ runtime, host, session, gone, onCancel, onEnded }: EndSessionProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const { list } = useStore(runtime.sessions)
  const state = useHostState(runtime)
  // While it ends, what was asked stays as it was.
  const [ending, setEnding] = useState<Ending | null>(null)
  const [refusal, setRefusal] = useState<string | null>(null)
  const { ends, outlives } = ending ?? endingOf(list, session.id)
  const away = state && whyAway(state, host)
  if (gone && ending === null) {
    return (
      <Sheet title={`“${session.name}” has ended`}>
        <Button label="Close" onPress={onCancel} />
      </Sheet>
    )
  }
  const end = () => {
    setEnding({ ends, outlives })
    setRefusal(null)
    runtime.request('session:close', { id: session.id, force: true }).then(onEnded, (error: unknown) => {
      setEnding(null)
      setRefusal(whyFailed(error, host))
    })
  }
  const problem = away ?? refusal
  return (
    <Sheet title={`End “${session.name}”?`}>
      {ends.length > 0 && (
        <>
          <Text size="secondary" tone="fgMuted">
            {ends.length === 1 ? 'This ends with it:' : 'These end with it:'}
          </Text>
          <ScrollView nestedScrollEnabled style={{ maxHeight: height * 0.4 }} contentContainerStyle={styles.ends}>
            {ends.map((each) => (
              <Ends key={each.id} session={each} />
            ))}
          </ScrollView>
        </>
      )}
      {outlives.length > 0 && (
        <Text size="secondary" tone="fgMuted">
          {`${listed(outlives.map(({ name }) => name))} will keep running.`}
        </Text>
      )}
      {problem !== null && (
        <Text size="secondary" tone={away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <View style={styles.actions}>
        <Button
          kind="danger"
          label={ending ? 'Ending…' : ends.length === 0 ? 'End session' : `End ${ends.length + 1} sessions`}
          disabled={ending !== null || away !== null}
          onPress={end}
        />
        <Button label="Cancel" onPress={onCancel} />
      </View>
    </Sheet>
  )
}

function Ends({ session }: { session: HostSession }) {
  const styles = useStyles()
  const isCommand = session.command !== null
  const tone = STATE_TONES[session.state]
  return (
    <View style={styles.ending}>
      {isCommand ? <Icon name="terminal" size={14} tone="fgMuted" /> : <BackendMark backend={session.backend} size={14} />}
      <Text size="secondary" mono={isCommand} numberOfLines={1} style={styles.name}>
        {session.name}
      </Text>
      {tone && (
        <Text size="meta" tone={tone}>
          {STATE_WORDS[session.state]}
        </Text>
      )}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  act: {
    minHeight: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: space.md,
    borderRadius: radius.island,
    overflow: 'hidden'
  },
  off: { opacity: 0.4 },
  pressed: { backgroundColor: colors.hover },
  why: { paddingHorizontal: space.md },
  ends: { gap: 6 },
  ending: {
    minHeight: 40,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
    paddingHorizontal: space.md,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  },
  name: { flex: 1, minWidth: 0 },
  actions: { gap: 10, paddingTop: space.xs }
}))
