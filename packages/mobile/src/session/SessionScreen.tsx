import { useIsFocused } from '@react-navigation/native'
import { useEffect, useMemo, useState } from 'react'
import { Keyboard, StyleSheet, View } from 'react-native'
import Animated, { FadeIn } from 'react-native-reanimated'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Loading } from '../components/Loading'
import { STATE_TONES, STATE_WORDS, StateDot } from '../components/Marks'
import { ReportedPlace } from '../components/ReportedPlace'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useCrashed, useHost, useHostDetails, useHostSession, useHostState, useStore } from '../hosts'
import { calledOf, isLive } from '../hosts/home'
import { PicturesContext } from '../pictures/context'
import { useTakesPictures } from '../pictures/takes'
import { type PageProps, type RootParams, useAppNavigation } from '../navigation/types'
import { useSeen } from '../notify/useSeen'
import { Links } from '../pages'
import type { Host, HostRuntime, HostSession, HostState } from '../runtime/types'
import { makeStyles, space, useReducedMotion } from '../theme'
import { Away } from './Away'
import { Chat } from './chat/Chat'
import { doingOf } from './agents'
import { useAgents } from './AgentsLine'
import { Composer } from './chat/Composer'
import { Conversation } from './chat/conversation'
import { FolderContext } from './chat/folder'
import { lastOf, type Outbox, outboxOf, pending } from './chat/outbox'
import { Pending } from './chat/Pending'
import { StatusLine } from './chat/StatusLine'
import { clock } from './clock'
import { EndedSheet } from './EndedSheet'
import { endedAs, useEnding } from './ending'
import { screenSince, useAwaySince, useLatest } from './since'
import { SessionMenuButton } from './SessionMenuButton'
import type { Held } from './terminal/size'
import { Terminal } from './terminal/Terminal'
import { type SessionView, ViewSwitch } from './ViewSwitch'

/** One session: what was said in it as a chat, and its terminal. */
export function SessionScreen({ route, navigation }: PageProps<'Session'>) {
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
  return (
    <Session
      key={`${hostId}/${sessionId}`}
      runtime={runtime}
      host={host}
      state={state}
      asked={route.params}
      onResumed={(sessionId, view) => navigation.setParams({ sessionId, view: view === 'terminal' ? view : undefined })}
    />
  )
}

interface SessionProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  /** What opened the page, another each time something does. */
  asked: RootParams['Session']
  /** The conversation goes on in another session, whose page this is from then on. */
  onResumed: (sessionId: number, view: SessionView) => void
}

function Session({ runtime, host, state, asked, onResumed }: SessionProps) {
  const { sessionId } = asked
  const styles = useStyles()
  const reduced = useReducedMotion()
  const now = useHostSession(runtime, sessionId)
  const crashed = useCrashed(runtime, sessionId)
  const session = useLatest(now ?? crashed)
  const navigation = useAppNavigation()
  const conversation = useConversation(runtime, sessionId, !reduced)
  const { phase, rows } = useStore(conversation.view)
  const outbox = useOutbox(runtime, sessionId, conversation)
  const { items, sends } = useStore(outbox.view)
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
  const gone = live && now === null
  const ending = useEnding(runtime, sessionId, gone && crashed === null)
  // One that a notification opened may never have been in a list.
  const ended = now === null && (crashed !== null || (gone && (session !== null || ending !== null)))
  const going = pending(items, rows)
  const onItsWay = going.length > 0 && <Pending items={going} outbox={outbox} live={live && !ended} />
  const takesPictures = useTakesPictures(state, session)
  const pictures = useMemo(() => ({ host: runtime, sessionId }), [runtime, sessionId])
  const look = (at: SessionView) => {
    Keyboard.dismiss()
    setChosen(at)
  }
  const agents = useAgents(runtime, sessionId)
  const place = [online ? (isCommand ? 'Command' : backend) : 'Not connected', host.name].filter(Boolean).join(' · ')
  const composer = (onClose?: () => void) => (
    <Composer
      host={runtime}
      sessionId={sessionId}
      session={session}
      agent={backend ?? ''}
      outbox={outbox}
      takesPictures={takesPictures}
      live={live && now !== null}
      showing={focused && view === (onClose ? 'terminal' : 'chat')}
      agents={agents}
      onTerminal={() => look('terminal')}
      onAnswered={(prompt, answer) => conversation.answered(prompt, answer)}
      {...(onClose && { onClose })}
    />
  )
  const conversationId = conversation.id ?? session?.conversationId ?? null
  const foot = ended && !isCommand && ((at: SessionView) => (
    <EndedSheet
      runtime={runtime}
      host={host}
      ended={endedAs(crashed, ending)}
      resumable={conversationId === null ? null : { sessionId, conversationId, agent: session?.agent }}
      live={online}
      agents={agents}
      showing={focused && view === at}
      onResumed={(id) => {
        outbox.moveTo(outboxOf(runtime, id))
        onResumed(id, view)
      }}
      onDismiss={
        crashed && (() => {
          runtime.dismiss(sessionId)
          navigation.goBack()
        })
      }
    />
  ))
  return (
    <FolderContext value={session?.folder ?? null}>
      <PageHeader title={session ? calledOf(session) : 'Session'} detail={<Place session={live ? (now ?? crashed) : null}>{place}</Place>}>
        {!isCommand && <ViewSwitch view={view} onChange={look} />}
        <SessionMenuButton hostId={host.id} session={now} />
      </PageHeader>
      {!online && (
        <Away
          host={host}
          state={state}
          asOf={asOf}
          onRetry={() => runtime.retry()}
        />
      )}
      <Links host={runtime} sessionId={sessionId}>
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
                  sends={sends}
                  foot={
                    <>
                      {onItsWay}
                      {live && now && <StatusLine session={now} />}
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
            {foot ? foot('chat') : composer()}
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
                terminal={{ kind: 'session', id: sessionId }}
                live={live && now !== null}
                showing={view === 'terminal' && focused}
                gone={ended}
                foot={foot ? foot('terminal') : null}
                agents={agents}
                messageBox={isCommand ? null : composer}
                onHeld={setScreen}
              />
            </Animated.View>
          </View>
        )}
      </Links>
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
  const styles = useStyles()
  // Its room stays, as the message box stands under it.
  if (phase === 'loading') return online ? <Loading /> : <View style={styles.views} />
  if (phase === 'none') {
    return (
      <Empty title={ended ? 'Nothing was said' : 'Nothing said yet'} detail={session?.folder} action={live && session && <StatusLine session={session} />} />
    )
  }
  return (
    <Empty
      title="Can’t show this conversation"
      action={
        online && (
          <>
            <Button small icon="terminal" label="Open terminal" onPress={onTerminal} />
            {live && session && <StatusLine session={session} />}
          </>
        )
      }
    />
  )
}

/** Where a session is, after a mark for what it is doing: null for one that is not known as it is now. */
function Place({ session, children }: { session: HostSession | null; children: string }) {
  const styles = useStyles()
  if (session && session.command !== null && STATE_TONES[session.state] !== null) {
    return (
      <ReportedPlace state={session.state} says={doingOf(session)}>
        {children}
      </ReportedPlace>
    )
  }
  return (
    <View
      accessible
      accessibilityLabel={[session && STATE_WORDS[session.state], children].filter(Boolean).join(', ')}
      style={styles.place}
    >
      {session && <StateDot session={session} {...(session.command !== null && { tone: 'success' })} />}
      <Text size="meta" tone="fgMuted" numberOfLines={1} style={styles.placeText}>
        {children}
      </Text>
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
  onItsWay: { paddingHorizontal: space.lg, paddingBottom: space.lg },
  place: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  placeText: { flexShrink: 1 }
}))
