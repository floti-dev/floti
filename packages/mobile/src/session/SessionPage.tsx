import { useEffect, useMemo, useState } from 'react'
import { Keyboard, StyleSheet, View } from 'react-native'
import Animated, { FadeIn } from 'react-native-reanimated'
import { STATE_TONES, STATE_WORDS, StateDot } from '../components/Marks'
import { Facts } from '../components/Facts'
import { ReportedPlace } from '../components/ReportedPlace'
import { PageHeader } from '../components/PageHeader'
import { useCrashed, useHostSession, useStore } from '../hosts'
import { isLive } from '../hosts/home'
import { PicturesContext } from '../pictures/context'
import { useTakesPictures } from '../pictures/takes'
import { type RootParams, useAppNavigation } from '../navigation/types'
import { useSeen } from '../notify/useSeen'
import { Links } from '../pages'
import type { Host, HostRuntime, HostSession, HostState } from '../runtime/types'
import { makeStyles, space, useReducedMotion } from '../theme'
import { Away } from './Away'
import { Chat, type ChatPlace, newPlace } from './chat/Chat'
import { doingOf } from './agents'
import { Composer } from './chat/Composer'
import { Conversation, PAGE } from '../../../core/src/chat/conversation'
import { FolderContext } from './chat/folder'
import { type Outbox, pending } from '../../../core/src/chat/outbox'
import { LOCAL_MODEL_PREFIX, localModelName } from '../../../core/src/models/modelList'
import { useLocalModels } from '../launch/useLocalModels'
import { outboxOf } from './chat/outboxes'
import { Pending } from './chat/Pending'
import { StatusLine } from './chat/StatusLine'
import { clock } from './clock'
import { EndedSheet } from './EndedSheet'
import { endedAs, useEnding } from './ending'
import type { GoTo } from './goTo'
import { LinkedWordsContext, useLinkedPages, useLinkedWords, useOpenLinked } from './linkedPages'
import { Pinned } from './Pager'
import { hasStrip, nameOf, type Panel, pageAfter, placeOf, type SessionPanel } from './panels'
import { NoConversation, useBackendName } from './parts'
import { screenSince, useAwaySince, useLatest } from './since'
import { SessionMenuButton } from './SessionMenuButton'
import { type Strip, useTasks } from './Strip'
import { useChangedFiles } from './useChangedFiles'
import type { Held } from './terminal/size'
import { Terminal } from './terminal/Terminal'
import { type SessionView, ViewSwitch } from './ViewSwitch'

/** What a session's page is left at, to come back to: its page is there only while it is on show or beside the one that is. */
export interface Kept {
  readonly conversation: Conversation
  readonly chat: ChatPlace
  view: SessionView
}

/** What was kept of the page of `session`, or what one that is new begins with. */
export function keptOf(all: Map<string, Kept>, host: HostRuntime, session: number): Kept {
  const key = String(session)
  const kept = all.get(key)
  if (kept) return kept
  const conversation = new Conversation({
    clock,
    before: (before) => host.request('conversation:before', { hostSessionId: session, before, limit: PAGE })
  })
  const begun: Kept = { conversation, chat: newPlace(), view: 'chat' }
  all.set(key, begun)
  return begun
}

interface SessionPageProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  panel: SessionPanel
  /** What the group is called whose pages these are. */
  group: string | null
  /** All the pages it is one of. */
  panels: readonly Panel[]
  goTo: GoTo
  /** What went to the page, another each time something does, or null where another page is on show. */
  asked: RootParams['Session'] | null
  kept: Kept
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
  /** The conversation goes on in another session, whose page this is from then on. */
  onResumed: (sessionId: number, view: SessionView) => void
}

/** One session: what was said in it as a chat, and its terminal. */
export function SessionPage({ runtime, host, state, panel, group, panels, goTo, asked, kept, showing, onResumed }: SessionPageProps) {
  const { id: sessionId } = panel
  const styles = useStyles()
  const reduced = useReducedMotion()
  const now = useHostSession(runtime, sessionId)
  const crashed = useCrashed(runtime, sessionId)
  const session = useLatest(now ?? crashed)
  const navigation = useAppNavigation()
  const conversation = useConversation(runtime, sessionId, kept.conversation, !reduced)
  const { phase, rows } = useStore(conversation.view)
  const using = useStore(conversation.using)
  // Asked only for a local model, as asking has the host look at its disk.
  const local = useLocalModels(using?.model?.startsWith(LOCAL_MODEL_PREFIX) === true ? runtime : null)
  const outbox = useOutbox(runtime, sessionId, conversation)
  const { items, sends } = useStore(outbox.view)
  const awaySince = useAwaySince(state)
  useSeen(runtime.id, sessionId, showing, outbox)
  const [screen, setScreen] = useState<Held | null>(null)
  // A command has no agent, so nothing records what was said in it.
  const isCommand = session !== null && session.command !== null
  const [chosen, setChosen] = useState<SessionView>(asked?.view ?? kept.view)
  const [opened, setOpened] = useState(asked)
  if (asked !== opened) {
    setOpened(asked)
    if (asked?.view) setChosen(asked.view)
  }
  useEffect(() => {
    kept.view = chosen
  }, [kept, chosen])
  const view = isCommand ? 'terminal' : chosen
  // Once looked at it stays, with its last screen, which an ended session cannot give again.
  const [looked, setLooked] = useState(false)
  if (view === 'terminal' && !looked) setLooked(true)
  const online = state.state === 'online'
  // Until its list has come, the host may know more of the session than the phone.
  const live = isLive({ state, sessions: useStore(runtime.sessions) })
  const asOf = view === 'chat' ? (phase === 'loading' ? null : awaySince) : screenSince(screen, awaySince)
  const backend = useBackendName(runtime, session?.backend ?? panel.was?.backend ?? null)
  const gone = live && now === null
  const ending = useEnding(runtime, sessionId, gone && crashed === null)
  // One that a notification opened may never have been in a list.
  const ended = now === null && (crashed !== null || (gone && (session !== null || panel.was !== null || ending !== null)))
  const going = pending(items, rows)
  const onItsWay = going.length > 0 && <Pending items={going} outbox={outbox} live={live && !ended} />
  const takesPictures = useTakesPictures(state, session)
  const pictures = useMemo(() => ({ host: runtime, sessionId }), [runtime, sessionId])
  const look = (at: SessionView) => {
    Keyboard.dismiss()
    if (at === 'terminal') runtime.opened.left(sessionId)
    setChosen(at)
  }
  const hasRows = phase === 'ready' || (phase === 'none' && going.length > 0)
  const onChat = showing && view === 'chat'
  useEffect(() => {
    if (showing && view === 'terminal') runtime.opened.none(sessionId)
    // What stands in place of rows there are none of.
    else if (onChat && !hasRows && phase !== 'loading') runtime.opened.drawn(sessionId)
  }, [runtime, sessionId, showing, view, onChat, hasRows, phase])
  const tasks = useTasks(runtime, sessionId)
  const changed = useChangedFiles(runtime, sessionId)
  const linked = useLinkedPages(runtime, sessionId)
  const words = useLinkedWords(linked, useOpenLinked(runtime))
  const strip: Strip | null = hasStrip(panels, tasks, changed, linked)
    ? { host: runtime, panels, on: panel.key, tasks, changed: { sessionId, files: changed }, linked: { sessionId, pages: linked }, goTo }
    : null
  const { was } = panel
  const name = session === null ? (was?.name ?? null) : nameOf({ ...panel, session })
  const under = placeOf(panel)
  const place = online
    ? (under ?? [group, isCommand ? 'Command' : backend, host.name].filter((fact) => fact !== null))
    : ['Not connected', ...(under ?? [host.name])]
  const composer = (onClose?: () => void) => (
    <Composer
      host={runtime}
      sessionId={sessionId}
      session={session}
      name={name}
      agent={backend ?? ''}
      outbox={outbox}
      takesPictures={takesPictures}
      using={using?.model === undefined ? using : { ...using, model: localModelName(using.model, local?.models) }}
      live={live && now !== null}
      showing={showing && view === (onClose ? 'terminal' : 'chat')}
      strip={strip}
      onTerminal={() => look('terminal')}
      onAnswered={(prompt, answer) => conversation.answered(prompt, answer)}
      {...(onClose && { onClose })}
    />
  )
  const conversationId = conversation.id ?? session?.conversationId ?? was?.conversationId ?? null
  const foot = ended && !isCommand && ((at: SessionView) => (
    <EndedSheet
      runtime={runtime}
      host={host}
      ended={endedAs(crashed, ending)}
      resumable={conversationId === null ? null : { sessionId, conversationId, agent: session?.agent }}
      live={online}
      strip={strip}
      showing={showing && view === at}
      onResumed={(id) => {
        outbox.moveTo(outboxOf(runtime, id))
        onResumed(id, view)
      }}
      onDismiss={
        crashed && (() => {
          const next = pageAfter(panels, panel.key)
          runtime.dismiss(sessionId)
          if (next === null || !goTo(next)) navigation.goBack()
        })
      }
    />
  ))
  return (
    <FolderContext value={session?.folder ?? null}>
      <Pinned style={styles.head}>
        <PageHeader title={name ?? 'Session'} detail={<Place session={live ? (now ?? crashed) : null} facts={place} />}>
          {!isCommand && <ViewSwitch view={view} onChange={look} />}
          <SessionMenuButton hostId={host.id} session={now} />
        </PageHeader>
      </Pinned>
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
            {hasRows ? (
              <PicturesContext value={pictures}>
                <LinkedWordsContext value={words}>
                  <Chat
                    conversation={conversation}
                    place={kept.chat}
                    sends={sends}
                    showing={onChat}
                    onDrawn={() => runtime.opened.drawn(sessionId)}
                    foot={
                      <>
                        {onItsWay}
                        {live && now && <StatusLine session={now} />}
                      </>
                    }
                  />
                </LinkedWordsContext>
              </PicturesContext>
            ) : (
              <>
                <NoConversation
                  phase={phase}
                  online={online}
                  live={live}
                  ended={ended}
                  folder={session?.folder}
                  session={session}
                  onTerminal={() => look('terminal')}
                />
                {onItsWay && <View style={styles.onItsWay}>{onItsWay}</View>}
              </>
            )}
            <Pinned>{foot ? foot('chat') : composer()}</Pinned>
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
                showing={view === 'terminal' && showing}
                gone={ended}
                foot={foot ? foot('terminal') : null}
                strip={strip}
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

/** Where a session is, after a mark for what it is doing: null for one that is not known as it is now. */
function Place({ session, facts }: { session: HostSession | null; facts: readonly string[] }) {
  const styles = useStyles()
  if (session && session.command !== null && STATE_TONES[session.state] !== null) {
    return <ReportedPlace state={session.state} says={doingOf(session)} facts={facts} />
  }
  return (
    <View
      accessible
      accessibilityLabel={[session && STATE_WORDS[session.state], ...facts].filter(Boolean).join(', ')}
      style={styles.place}
    >
      {session && <StateDot session={session} {...(session.command !== null && { tone: 'success' })} />}
      <Facts facts={facts} />
    </View>
  )
}

/** The session's conversation, followed while its page is there. */
function useConversation(host: HostRuntime, sessionId: number, conversation: Conversation, motion: boolean): Conversation {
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
  useEffect(() => outbox.follow(conversation), [outbox, conversation])
  return outbox
}

const useStyles = makeStyles(({ colors }) => ({
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  views: { flex: 1 },
  view: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  // Said outright: Android keeps the 0 of an opacity that is taken away.
  shown: { opacity: 1 },
  hidden: { opacity: 0 },
  onItsWay: { paddingHorizontal: space.lg, paddingBottom: space.lg },
  place: { flexDirection: 'row', alignItems: 'center', gap: 6 }
}))
