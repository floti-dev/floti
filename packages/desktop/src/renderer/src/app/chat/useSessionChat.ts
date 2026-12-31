import { useEffect, useLayoutEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { contextFacts, hostTakesPictures, modelName, offersStop, readCommands, stateOf, type Command, type Published, type Store } from '@floti/core/chat'
import { LOCAL_HOST_KEY, localModelName, sessionLabel, stoppedText, waitsOnLine, type SessionActivityState, type SessionRecord } from '@floti/core/types'
import { useOwnWindow, type ChatActions, type ChatProps } from '@floti/ui'
import { desktop, hostChats } from '../bridge'
import { useLocalModelsFor } from '../HostLocalModels'
import { SessionChats, type SessionChat } from './sessionChat'

/** Every session's chat in this window. */
export const sessionChats = new SessionChats(hostChats)

/** A command line that no agent runs in, which takes no picture. */
const PLAIN = 'shell'

export interface SessionChatOf {
  host: string
  session: SessionRecord
  /** The agent, as the host names it. */
  agent: ChatProps['agent']
  /** The project it runs in, by its name. */
  project: string
  activity: SessionActivityState | null
  /** Since when it has done what it does, epoch ms. */
  since: number | null
  artifacts: ChatProps['artifacts']
  childSessions: ChatProps['childSessions']
  linkedPages: ChatProps['linkedPages']
  /** Whether the window's one main button may be in this chat. */
  main: boolean
  /** Goes on with a session that has ended, or null where that cannot be. */
  onResume: (() => void) | null
  onTerminal: () => void
  onOpenArtifact: (artifact: Published) => void
  /** The same function each time, as every row is drawn with it. */
  onOpenChild: ChatActions['onOpenChild']
  onOpenFile: ChatActions['onOpenFile']
  onOpenLinked: ChatActions['onOpenLinked']
  side?: ChatProps['side']
  boxRef?: ChatProps['boxRef']
}

const useStore = <T>(store: Store<T>): T => useSyncExternalStore(store.subscribe, store.get)

/** What `Chat` draws one session's conversation from. */
export function useSessionChat({ host, session, agent, project, activity, since, artifacts, childSessions, linkedPages, main, onResume, onTerminal, onOpenArtifact, onOpenChild, onOpenFile, onOpenLinked, side, boxRef }: SessionChatOf): ChatProps {
  const { id, cwd: folder, backend } = session
  const running = session.status === 'running'
  const chat = sessionChats.of(host, id)
  const state = useStore(chat.host.state)
  const online = state.state === 'online'
  const live = online && running
  const outbox = useStore(chat.outbox.view)
  const standing = useStore(chat.stop.standing)
  const using = useStore(chat.conversation.using)
  const localModels = useLocalModelsFor(host, using?.model)
  const lastAnswered = useStore(chat.answering.last)
  const commands = useCommands(chat, folder, backend, live && outbox.draft.startsWith('/'))
  const does = running ? (activity?.activity ?? null) : null

  const view = useOwnWindow()
  useEffect(() => chat.does(does), [chat, does])
  useEffect(() => chat.tell(running, online), [chat, running, online])
  useEffect(() => {
    const motion = view.matchMedia('(prefers-reduced-motion: reduce)')
    return chat.look(motion.matches)
  }, [chat, view])
  // Told of each change in what the session does.
  useEffect(() => () => chat.stop.turned(), [chat, does, since])

  const prompt = does === 'waiting' ? activity?.prompt : undefined
  const asked = prompt === undefined ? null : stateOf(lastAnswered, prompt.id)
  const promptId = prompt?.id
  useLayoutEffect(() => {
    if (promptId !== undefined) chat.answering.came()
  }, [chat, promptId])

  const said = online ? hostTakesPictures(state.welcome) : null
  const [takes, setTakes] = useState(said ?? false)
  if (said !== null && said !== takes) setTakes(said)

  const actions = useMemo<ChatActions>(
    () => ({
      onEarlier: () => chat.conversation.showEarlier(),
      onLatest: () => chat.conversation.showLatest(),
      onShowAll: () => chat.conversation.showAll(),
      onWrite: (draft) => chat.outbox.write(draft),
      onSend: () => {
        if (chat.send(commands)) onTerminal()
      },
      onStop: () => chat.stop.press(),
      onAddPictures: (files) => chat.addPictures(files),
      onRemovePicture: (key) => chat.outbox.detach(key),
      onAddFile:
        host === LOCAL_HOST_KEY
          ? () => {
              void desktop.invoke('path:chooseFile', { title: 'Add a file', any: true }).then(({ path }) => path !== null && chat.addPath(path))
            }
          : undefined,
      onCancel: (key) => chat.outbox.cancel(key),
      onSendNow: (key) => chat.outbox.sendNow(key),
      onDismiss: (key) => chat.outbox.dismiss(key),
      onSendAgain: (key) => chat.outbox.sendAgain(key),
      onAnswer: (asks, answer) => chat.answering.give(asks, answer),
      onTerminal,
      onOpenLink: (url) => void desktop.invoke('shell:openExternal', { url }),
      onOpenArtifact,
      onOpenChild,
      onOpenFile,
      onOpenLinked,
      onCopy: async (text) => (await desktop.invoke('clipboard:write', text)).outcome !== 'refused'
    }),
    [chat, host, commands, onTerminal, onOpenArtifact, onOpenChild, onOpenFile, onOpenLinked]
  )

  return {
    agent,
    name: sessionLabel(session),
    folder,
    place: chat.place,
    conversation: useStore(chat.conversation.view),
    revealing: chat.conversation.revealing,
    enters: useMemo(() => (key: string) => chat.conversation.enters(key), [chat]),
    outbox,
    commands,
    takesPictures: takes && backend !== PLAIN,
    facts: { model: using?.model === undefined ? null : modelName(localModelName(using.model, localModels)), project, branch: session.branch ?? null, context: contextFacts(using) },
    status:
      does === 'busy'
        ? { state: 'working', since, ...(activity?.doing === undefined ? {} : { doing: activity.doing, progress: activity.progress }) }
        : does === 'error'
          ? { state: 'error', says: activity?.message ?? null }
          : null,
    stop: offersStop({ state: does === 'busy' ? 'working' : (does ?? '') }, live, standing) ? standing : null,
    request: prompt !== undefined && asked !== null && asked.standing !== 'answered' ? { prompt, state: asked } : null,
    asks: live && does === 'waiting' && prompt === undefined ? (activity?.waitingFor ? waitsOnLine(activity.waitingFor) : 'Waiting for you') : null,
    ended: running ? null : { says: endedLine(session), onResume },
    live,
    main,
    pictures: chat.pictures,
    artifacts,
    childSessions,
    linkedPages,
    side,
    boxRef,
    actions
  }
}

/** How a session ended, as its terminal says it. */
function endedLine(session: SessionRecord): string {
  if (session.status === 'lost') return 'Session lost'
  return stoppedText(session) ?? (session.exitCode === null ? 'Session ended' : `Session exited with code ${String(session.exitCode)}`)
}

const NONE: readonly Command[] = []

/** What the session takes, read each time it comes to be `wanted`: the last one read stands until then. */
function useCommands(chat: SessionChat, folder: string, backend: string | undefined, wanted: boolean): readonly Command[] {
  const [read, setRead] = useState<{ of: SessionChat; commands: readonly Command[] } | null>(null)
  useEffect(() => {
    if (!wanted || backend === undefined) return
    let left = false
    const host = { state: chat.host.state, request: chat.host.ask }
    readCommands(host, { id: chat.session, folder, backend }).then(
      (commands) => {
        if (!left) setRead({ of: chat, commands })
      },
      // Nothing is offered, and a command can still be typed.
      () => {}
    )
    return () => {
      left = true
    }
  }, [chat, folder, backend, wanted])
  return read?.of === chat ? read.commands : NONE
}
