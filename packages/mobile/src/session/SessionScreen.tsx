import { useIsFocused } from '@react-navigation/native'
import { useEffect, useMemo, useState } from 'react'
import { Keyboard, StyleSheet, View } from 'react-native'
import Animated, { FadeIn } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Icon } from '../components/Icon'
import { Loading } from '../components/Loading'
import { STATE_TONES, STATE_WORDS } from '../components/Marks'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostSession, useHostState, useStore } from '../hosts'
import { calledOf, isLive } from '../hosts/home'
import { PicturesContext } from '../pictures/context'
import { useTakesPictures } from '../pictures/takes'
import type { PageProps, RootParams } from '../navigation/types'
import { LEVEL_NAMES } from '../notify/levels'
import { useSeen } from '../notify/useSeen'
import type { Host, HostRuntime, HostSession, HostState } from '../runtime/types'
import { makeStyles, space, useReducedMotion, useTheme } from '../theme'
import { Away } from './Away'
import { Chat } from './chat/Chat'
import { Composer } from './chat/Composer'
import { Conversation } from './chat/conversation'
import { FolderContext } from './chat/folder'
import { lastOf, type Outbox, outboxOf, pending } from './chat/outbox'
import { Pending } from './chat/Pending'
import { StatusLine } from './chat/StatusLine'
import { clock } from './clock'
import { FamilyStrip } from './FamilyStrip'
import { SessionMenuButton } from './SessionMenuButton'
import type { Held } from './terminal/screen'
import { Terminal } from './terminal/Terminal'
import { type SessionView, ViewSwitch } from './ViewSwitch'

/** One session: what was said in it as a chat, and its terminal. */
export function SessionScreen({ route }: PageProps<'Session'>) {
  const { hostId, sessionId } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  if (!runtime || !host || !state) {
    return (
      <>
        <PageHeader title="Session" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return <Session key={`${hostId}/${sessionId}`} runtime={runtime} host={host} state={state} asked={route.params} />
}

interface SessionProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  /** What opened the page, another each time something does. */
  asked: RootParams['Session']
}

function Session({ runtime, host, state, asked }: SessionProps) {
  const { sessionId } = asked
  const styles = useStyles()
  const reduced = useReducedMotion()
  const now = useHostSession(runtime, sessionId)
  const session = useLatest(now)
  const conversation = useConversation(runtime, sessionId, !reduced)
  const { phase, rows } = useStore(conversation.view)
  const outbox = useOutbox(runtime, sessionId, conversation)
  const { items, sends } = useStore(outbox.view)
  const { bottom } = useSafeAreaInsets()
  const awaySince = useAwaySince(state)
  // A page over this one leaves it mounted.
  const focused = useIsFocused()
  useSeen(runtime.id, sessionId, focused, outbox)
  const [screen, setScreen] = useState<Held | null>(null)
  // A command has no agent, so nothing records what was said in it.
  const isCommand = session !== null && session.command !== null
  const [chosen, setChosen] = useState<SessionView>(asked.view ?? 'chat')
  const [opened, setOpened] = useState(asked)
  if (asked !== opened) {
    setOpened(asked)
    if (asked.view) setChosen(asked.view)
  }
  const view = isCommand ? 'terminal' : chosen
  // Once looked at it stays, with its last screen, which an ended session cannot give again.
  const [looked, setLooked] = useState(false)
  if (view === 'terminal' && !looked) setLooked(true)
  const online = state.state === 'online'
  // Until its list has come, the host may know more of the session than the phone.
  const live = isLive({ state, sessions: useStore(runtime.sessions) })
  const asOf = view === 'chat' ? (phase === 'loading' ? null : awaySince) : screenSince(screen, awaySince)
  const backend = useBackendName(state, session?.backend ?? null)
  const ended = live && session !== null && now === null
  const going = pending(items, rows)
  const onItsWay = going.length > 0 && <Pending items={going} outbox={outbox} live={live && !ended} />
  const takesPictures = useTakesPictures(state, session)
  const pictures = useMemo(() => ({ host: runtime, sessionId }), [runtime, sessionId])
  const look = (at: SessionView) => {
    Keyboard.dismiss()
    setChosen(at)
  }
  const place = [online ? (isCommand ? 'Command' : backend) : 'Not connected', host.name].filter(Boolean).join(' · ')
  return (
    <FolderContext value={session?.folder ?? null}>
      <PageHeader title={session ? calledOf(session) : 'Session'} detail={<Place session={live ? now : null}>{place}</Place>}>
        <SessionMenuButton hostId={host.id} session={now} />
      </PageHeader>
      <FamilyStrip runtime={runtime} sessionId={sessionId} live={live} />
      {!isCommand && <ViewSwitch view={view} onChange={look} />}
      {!online && (
        <Away
          host={host}
          state={state}
          asOf={asOf}
          onRetry={() => runtime.retry()}
        />
      )}
      <View style={styles.views}>
        {!isCommand && (
          // It stays under the terminal, where the user left it.
          <View
            style={styles.view}
            accessibilityElementsHidden={view !== 'chat'}
            importantForAccessibility={view === 'chat' ? 'auto' : 'no-hide-descendants'}
          >
            {phase === 'ready' || (phase === 'none' && onItsWay) ? (
              <PicturesContext value={pictures}>
                <Chat
                  conversation={conversation}
                  bottom={ended ? bottom : 0}
                  sends={sends}
                  foot={
                    <>
                      {onItsWay}
                      {live && now && <StatusLine session={now} />}
                      {ended && (
                        <Text size="small" tone="fgSubtle" style={styles.ended}>
                          This session has ended.
                        </Text>
                      )}
                    </>
                  }
                />
              </PicturesContext>
            ) : (
              <>
                <NoConversation
                  phase={phase}
                  online={online}
                  live={live}
                  ended={ended}
                  session={session}
                  onTerminal={() => look('terminal')}
                />
                {onItsWay && <View style={styles.onItsWay}>{onItsWay}</View>}
              </>
            )}
            {!ended && (
              <Composer
                host={runtime}
                sessionId={sessionId}
                session={session}
                agent={backend ?? ''}
                outbox={outbox}
                takesPictures={takesPictures}
                live={live && now !== null}
                onTerminal={() => look('terminal')}
                onAnswered={(prompt, answer) => conversation.answered(prompt, answer)}
              />
            )}
          </View>
        )}
        {looked && (
          <View
            style={[styles.view, view === 'terminal' ? styles.shown : styles.hidden]}
            pointerEvents={view === 'terminal' ? 'auto' : 'none'}
            accessibilityElementsHidden={view !== 'terminal'}
            importantForAccessibility={view === 'terminal' ? 'auto' : 'no-hide-descendants'}
          >
            <Animated.View entering={reduced ? undefined : FadeIn.duration(140)} style={styles.views}>
              <Terminal
                host={runtime}
                sessionId={sessionId}
                live={live && now !== null}
                showing={view === 'terminal' && focused}
                onHeld={setScreen}
              />
            </Animated.View>
          </View>
        )}
      </View>
    </FolderContext>
  )
}

interface NoConversationProps {
  phase: 'loading' | 'none' | 'unknown'
  online: boolean
  /** Whether what the session is doing is known as it is now. */
  live: boolean
  ended: boolean
  session: HostSession | null
  onTerminal: () => void
}

/** In place of a chat there is none of, saying which of the reasons it is. */
function NoConversation({ phase, online, live, ended, session, onTerminal }: NoConversationProps) {
  if (ended) return <Empty title="This session has ended" />
  if (phase === 'loading') return online ? <Loading /> : null
  if (phase === 'none') {
    return (
      <Empty title="Nothing said yet" detail={session?.folder} action={live && session && <StatusLine session={session} />} />
    )
  }
  return (
    <Empty
      title="Can’t show this conversation"
      action={
        online && (
          <>
            <Button small icon="terminal" label="Open the terminal" onPress={onTerminal} />
            {live && session && <StatusLine session={session} />}
          </>
        )
      }
    >
      You can still use the terminal.
    </Empty>
  )
}

/**
 * Where a session is, after a dot for what it is doing, and before a bell where the user chose how much of it their
 * phones are told: null for one that is not known as it is now.
 */
function Place({ session, children }: { session: HostSession | null; children: string }) {
  const styles = useStyles()
  const { colors } = useTheme()
  const tone = session && (session.command === null ? STATE_TONES[session.state] : 'success')
  const chosen = session?.notify && !session.notify.isDefault ? session.notify.level : null
  const words = [session && STATE_WORDS[session.state], children, chosen && `Notifications: ${LEVEL_NAMES[chosen]}`]
  return (
    <View
      accessible
      accessibilityLabel={words.filter(Boolean).join(', ')}
      style={styles.place}
    >
      {tone && <View style={[styles.dot, { backgroundColor: colors[tone] }]} />}
      <Text size="meta" tone="fgSubtle" numberOfLines={1} style={styles.placeText}>
        {children}
      </Text>
      {chosen && <Icon name={chosen === 'off' ? 'bellOff' : 'bell'} size={12} tone="fgSubtle" />}
    </View>
  )
}

/** The session's conversation, followed while its page is there. */
function useConversation(host: HostRuntime, sessionId: number, motion: boolean): Conversation {
  const [conversation] = useState(
    () =>
      new Conversation({
        clock,
        before: (before) => host.request('conversation:before', { hostSessionId: sessionId, before, limit: 200 })
      })
  )
  useEffect(() => conversation.setMotion(motion), [conversation, motion])
  useEffect(() => {
    const following = host.subscribe('session:conversation', { hostSessionId: sessionId }, conversation)
    return () => {
      following.unsubscribe()
      conversation.showAll()
    }
  }, [host, sessionId, conversation])
  return conversation
}

/** What the user writes to the session, with the host's list of it followed while its page is there. */
function useOutbox(host: HostRuntime, sessionId: number, conversation: Conversation): Outbox {
  const outbox = outboxOf(host, sessionId)
  useEffect(() => outbox.follow(() => lastOf(conversation.view.get().rows)), [outbox, conversation])
  return outbox
}

/** What was last known of a session, which its host stops listing when it ends. */
function useLatest(now: HostSession | null): HostSession | null {
  const [latest, setLatest] = useState(now)
  if (now !== null && now !== latest) setLatest(now)
  return now ?? latest
}

/** When the host went away, epoch ms, or null while it is here. */
function useAwaySince(state: HostState): number | null {
  const online = state.state === 'online'
  const [since, setSince] = useState<number | null>(null)
  if (online && since !== null) setSince(null)
  if (!online && since === null) setSince(clock.now())
  return since
}

/** From when the terminal's screen is while its host is away: it may have been left before that. */
function screenSince(screen: Held | null, awaySince: number | null): number | null {
  if (screen === null || awaySince === null) return null
  return Math.min(screen.until ?? awaySince, awaySince)
}

/** What the session's program is called, as its host last said. */
function useBackendName(state: HostState, id: string | null): string | null {
  const names = state.state === 'online' ? state.welcome.backends : null
  const [held, setHeld] = useState(names)
  if (names !== null && names !== held) setHeld(names)
  return (names ?? held)?.find((backend) => backend.id === id)?.name ?? id
}

const useStyles = makeStyles(({ colors }) => ({
  views: { flex: 1 },
  view: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  // Said outright: Android keeps the 0 of an opacity that is taken away.
  shown: { opacity: 1 },
  hidden: { opacity: 0 },
  ended: { paddingTop: 14 },
  onItsWay: { paddingHorizontal: space.lg, paddingBottom: space.lg },
  place: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  placeText: { flexShrink: 1 },
  dot: { width: 6, height: 6, borderRadius: 3 }
}))
