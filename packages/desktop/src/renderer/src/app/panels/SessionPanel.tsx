import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, type JSX } from 'react'
import { pageFinder, pageNames, type ChangedFile, type PluginLink, type Published } from '@floti/core/chat'
import {
  CLAUDE_CODE_BACKEND,
  PLAIN_BACKEND,
  reportNote,
  sessionLabel,
  type KeptArtifact,
  type SessionActivityState,
  type SessionRecord,
  type SessionView
} from '@floti/core/types'
import { agentCliName, Chat, ChatIcon, ChatSideIcon, ConsoleIcon, HostLostBanner, ReportNote, type ChatProps, type PanelAction } from '@floti/ui'
import { sessionChats, useSessionChat } from '../chat/useSessionChat'
import { given } from '../speech'
import { useTalk } from '../speech/useTalk'
import { TerminalPane, type TerminalPaneProps } from '../TerminalPane'
import { SessionCapsules, type SessionCapsulesProps } from './SessionCapsules'
import { useSessionLinks } from './useSessionLinks'
import { useSessionSide, type SessionSideOf } from './useSessionSide'

export interface SessionPanelProps extends Pick<SessionCapsulesProps, 'family' | 'pages' | 'nowOf' | 'isOpen' | 'now' | 'onOpenPage'> {
  /** What only its chat's side is given. */
  side: Pick<SessionSideOf, 'pages' | 'publicArtifacts' | 'iconOf' | 'shown' | 'resources' | 'onLook' | 'hidden' | 'onOffered' | 'onOpenPort'>
  host: string
  session: SessionRecord
  /** The project it runs in, by its name. */
  project: string
  /** Its keyboard is here. */
  focused: boolean
  view: SessionView
  /** What the terminal is given beside its session. */
  terminal: Omit<TerminalPaneProps, 'session' | 'host' | 'active'>
  activity: SessionActivityState | null
  /** The pages its host keeps, or undefined while that is not known. */
  artifacts: readonly KeptArtifact[] | undefined
  onOpenChild: (child: number) => void
  onView: (host: string, session: number, view: SessionView) => void
  onOpenArtifact: (host: string, session: number, artifact: Published) => void
  /** Opens a file the chat names, from the session's folder on or whole. */
  onOpenFile: (host: string, session: Pick<SessionRecord, 'id' | 'cwd'>, path: string, line: number | null) => void
  /** Shows what the session and those below it changed in a file. */
  onOpenEdits: (host: string, session: SessionRecord, file: ChangedFile) => void
  /** Opens the page of a plugin that is linked in the session, or goes to the one that is open. */
  onOpenLink: (host: string, session: number, link: PluginLink) => void
  /** Says why something asked for in the chat was not done. */
  onTrouble: (why: string) => void
}

/** A session's panel: its terminal or its chat, under what it last reported and with what it started. */
export function SessionPanel(props: SessionPanelProps): JSX.Element {
  const { host, session, focused, view, terminal, family, pages, nowOf, isOpen, now, onOpenChild, onOpenPage } = props
  const note = reportNote(session)
  return (
    <div className="absolute inset-0 flex flex-col">
      {/* A later report is another note, which starts folded. */}
      {note !== null && <ReportNote key={note.at} label={note.label} text={note.text} />}
      {view === 'chat' ? (
        <ChatView {...props} />
      ) : (
        <>
          <div className="relative min-h-0 flex-1">
            <TerminalPane session={session} host={host} active={focused} {...terminal} />
          </div>
          <SessionCapsules key={session.id} session={session.id} {...{ host, family, pages, nowOf, isOpen, now, onOpenPage }} main={focused} onOpen={onOpenChild} />
        </>
      )}
    </div>
  )
}

function ChatView({
  host,
  session,
  project,
  focused,
  terminal,
  activity,
  artifacts,
  family,
  side,
  nowOf,
  isOpen,
  now,
  onOpenChild,
  onOpenPage,
  onView,
  onOpenArtifact,
  onOpenFile,
  onOpenEdits,
  onOpenLink,
  onTrouble
}: SessionPanelProps): JSX.Element {
  const { id, cwd, status } = session
  const { onResume, lost, hostLost } = terminal
  const backend = session.backend ?? CLAUDE_CODE_BACKEND
  const box = useRef<HTMLTextAreaElement>(null)
  const isRunning = status === 'running'

  const resume = (): void => {
    void onResume?.()?.then((why) => {
      if (why !== null) onTrouble(why)
    })
  }
  const restore = status === 'lost' && lost?.restoreReady === true ? lost.onRestore : null

  // The window's calls and lists are new at each draw, and every row of the chat is drawn with these.
  const openChild = useRef(onOpenChild)
  useLayoutEffect(() => {
    openChild.current = onOpenChild
  })
  const started = JSON.stringify((family?.children ?? []).map(({ session: child }) => [child.name, { id: child.id, label: sessionLabel(child) }]))
  const childSessions = useMemo((): ChatProps['childSessions'] => new Map(JSON.parse(started)), [started])

  const links = useSessionLinks(host, id)
  const names = JSON.stringify(pageNames(links))
  const openLinked = (id: string): void => {
    const link = links.find((each) => each.id === id)
    if (link !== undefined) onOpenLink(host, session.id, link)
  }
  const openNamed = useRef(openLinked)
  useLayoutEffect(() => {
    openNamed.current = openLinked
  })

  const chat = useSessionChat({
    host,
    session,
    agent: { backend, name: backend === PLAIN_BACKEND ? (session.agent ?? agentCliName(backend)) : agentCliName(backend) },
    project,
    activity,
    since: nowOf(session).since,
    artifacts: useMemo(() => (artifacts === undefined ? null : new Map(artifacts.map((each) => [each.id, each.title]))), [artifacts]),
    childSessions,
    linkedPages: useMemo(() => pageFinder(JSON.parse(names)), [names]),
    main: focused,
    onResume: restore ?? (onResume === undefined ? null : resume),
    onTerminal: useCallback(() => onView(host, id, 'terminal'), [onView, host, id]),
    onOpenArtifact: useCallback((artifact: Published) => onOpenArtifact(host, id, artifact), [onOpenArtifact, host, id]),
    onOpenChild: useCallback((child: number) => openChild.current(child), []),
    onOpenFile: useCallback((path: string, line: number | null) => onOpenFile(host, { id, cwd }, path, line), [onOpenFile, host, id, cwd]),
    onOpenLinked: useCallback((link: string) => openNamed.current(link), []),
    side: useSessionSide({ host, session, artifacts, family, links, nowOf, isOpen, now, onOpenArtifact, onOpenEdits, onOpenPage, onOpenLinked: openLinked, onTrouble, ...side }),
    boxRef: box
  })

  const talk = useTalk(
    `chat:${host}:${String(id)}`,
    {
      element: () => box.current,
      mark: () => null,
      say: (words, _mark, original) => {
        if (given.sessionNow(host, id).run === null) return 'Not written. The session ended.'
        const at = box.current
        sessionChats.of(host, id).outbox.say(words, at === null ? undefined : { start: at.selectionStart, end: at.selectionEnd }, original)
        return null
      },
      focus: () => box.current?.focus({ preventScroll: true })
    },
    isRunning
  )

  useEffect(() => {
    if (focused && isRunning) box.current?.focus({ preventScroll: true })
  }, [focused, isRunning])

  return (
    <>
      {isRunning && hostLost !== undefined && <HostLostBanner {...hostLost} />}
      <div className="@container-size relative min-h-0 flex-1">
        <Chat {...chat} talk={talk} />
      </div>
    </>
  )
}

/** What hides a chat's side and shows it again, in its session's header. */
export const sideSwitch = (hidden: boolean, onHidden: (hidden: boolean) => void): PanelAction => ({
  id: 'side',
  label: hidden ? 'Show side' : 'Hide side',
  icon: <ChatSideIcon width={15} height={15} />,
  onPress: () => onHidden(!hidden)
})

/** The switch in a session's header, named by the view it goes to. */
export const viewSwitch = (view: SessionView, onView: (view: SessionView) => void): PanelAction =>
  view === 'chat'
    ? { id: 'view', label: 'Terminal', icon: <ConsoleIcon width={15} height={15} />, onPress: () => onView('terminal') }
    : { id: 'view', label: 'Chat', icon: <ChatIcon width={15} height={15} />, onPress: () => onView('chat') }
