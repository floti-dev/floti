import { useIsFocused } from '@react-navigation/native'
import { useEffect, useMemo, useState } from 'react'
import { PageHeader } from '../components/PageHeader'
import { useNow, useStore } from '../hosts'
import { folderName } from '../hosts/home'
import { Links } from '../pages'
import { PicturesContext } from '../pictures/context'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { Away } from '../session/Away'
import { AuthorContext } from '../session/chat/author'
import { Chat, newPlace } from '../session/chat/Chat'
import { Conversation, PAGE } from '../../../core/src/chat/conversation'
import { FolderContext } from '../session/chat/folder'
import { clock } from '../session/clock'
import { EndedSheet } from '../session/EndedSheet'
import { NoConversation, useBackendName } from '../session/parts'
import { useAwaySince } from '../session/since'
import { agoOf, type PastSession } from './past'
import { readPast } from './reading'

/** How often the age on the page moves. */
const TICK = 60_000

interface PastProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  past: PastSession
  /** It goes on in the session `id`, whose page this is from then on. */
  onResumed: (id: number) => void
}

/** A session from History: what was said in it, to read, and Resume. */
export function Past({ runtime, host, state, past, onResumed }: PastProps) {
  const { sessionId, conversationId, name, backend, folder, agent, at } = past
  const conversation = usePast(runtime, past)
  const { phase } = useStore(conversation.view)
  const [place] = useState(newPlace)
  const now = useNow(TICK)
  const awaySince = useAwaySince(state)
  const showing = useIsFocused()
  const drawn = () => {
    if (sessionId !== null) runtime.opened.drawn(sessionId)
  }
  const standsIn = showing && phase !== 'ready' && phase !== 'loading'
  useEffect(() => {
    if (standsIn && sessionId !== null) runtime.opened.drawn(sessionId)
  }, [runtime, sessionId, standsIn])
  const online = state.state === 'online'
  const program = useBackendName(runtime, backend) ?? backend
  const author = useMemo(() => ({ backend, name: program }), [backend, program])
  const pictures = useMemo(() => (sessionId === null ? null : { host: runtime, sessionId }), [runtime, sessionId])
  return (
    <FolderContext value={folder}>
      <PageHeader title={name} facts={[online ? program : 'Not connected', folderName(folder), host.name]} />
      {!online && <Away host={host} state={state} asOf={phase === 'loading' ? null : awaySince} onRetry={() => runtime.retry()} />}
      <Links host={runtime} sessionId={sessionId}>
        {phase === 'ready' ? (
          <PicturesContext value={pictures}>
            <AuthorContext value={author}>
              <Chat conversation={conversation} place={place} sends={0} foot={null} showing={showing} onDrawn={drawn} />
            </AuthorContext>
          </PicturesContext>
        ) : (
          <NoConversation phase={phase} online={online} live={false} ended folder={folder} session={null} onTerminal={null} />
        )}
      </Links>
      <EndedSheet
        runtime={runtime}
        host={host}
        ended={{ crashed: false, title: 'Session ended', detail: agoOf(at, now) }}
        icon="clock"
        resumable={{ sessionId, conversationId, agent }}
        live={online}
        strip={null}
        showing={showing}
        onResumed={onResumed}
        onDismiss={null}
      />
    </FolderContext>
  )
}

/** What was said in it, read while its page is there. */
function usePast(host: HostRuntime, past: PastSession): Conversation {
  const { sessionId } = past
  const [conversation] = useState(
    () =>
      new Conversation({
        clock,
        before: (before) =>
          sessionId === null
            ? Promise.resolve({ blocks: [], hasEarlier: false })
            : host.request('conversation:before', { hostSessionId: sessionId, before, limit: PAGE })
      })
  )
  useEffect(() => readPast(host, past, conversation), [host, past, conversation])
  return conversation
}
