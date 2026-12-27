import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { filesOf, wholePath } from '@floti/core/chat'
import { paneId, type KeptArtifact, type SessionRecord, type SessionResources } from '@floti/core/types'
import type { ChatProps, PageCapsule, PanelCapsule } from '@floti/ui'
import { artifactRef } from '../artifacts'
import { hostChats } from '../bridge'
import { sessionChats } from '../chat/useSessionChat'
import { isMadeBy, spelled } from '../sessionOwners'
import { useSecondsClock } from '../sessionView'
import type { ShownPanels } from './shownPanels'
import { runsOf, type Tasks } from './sideRuns'
import { useCapsules, type CapsulesFrom } from './useCapsules'

export interface SessionSideOf extends CapsulesFrom {
  session: SessionRecord
  /** The pages its host keeps, or undefined while that is not known. */
  artifacts: readonly KeptArtifact[] | undefined
  /** Which of those anybody who has the link can open. */
  publicArtifacts: ReadonlySet<string>
  /** Every web page it drives, but for one with a panel somewhere else. */
  pages: readonly PageCapsule[]
  /** The panels set aside in the arrangement on show that are found here. */
  panels: readonly PanelCapsule[]
  shown: ShownPanels
  /** What each session of its host holds, while somebody looks (`onLook`). */
  resources: ReadonlyMap<number, SessionResources>
  /** Has the host look which ports its sessions hold, until it is told to stop. */
  onLook: (host: string, on: boolean) => void
  hidden: boolean
  /** Its chat has a side to hide or show, or no longer. */
  onOffered: (host: string, session: number, offered: boolean) => void
  onOpenArtifact: (host: string, session: number, artifact: { id: string; version: number }) => void
  onOpenPage: (page: number) => void
  onOpenPanel: (panel: string) => void
  onOpenPort: (host: string, session: number, port: number) => void
}

/** What a session has beside its conversation, for its chat to draw. */
export function useSessionSide(props: SessionSideOf): NonNullable<ChatProps['side']> {
  const { host, session, artifacts, publicArtifacts, pages, panels, shown, resources, onLook, onOffered, now } = props
  const { id, cwd } = session
  const { capsules, onAnswer } = useCapsules(props)
  const { conversation } = sessionChats.of(host, id)
  const work = useSyncExternalStore(conversation.work.subscribe, conversation.work.get)
  const files = useMemo(() => filesOf(work.edits, cwd), [work.edits, cwd])

  const isRunning = session.status === 'running'
  const tasks = useTasks(host, id, isRunning)
  const commands = capsules.filter(({ backend }) => backend === null)
  const looks = (isRunning && (tasks?.length ?? 0) > 0) || commands.some(({ state }) => state === 'running' || state === 'busy')
  useEffect(() => {
    if (!looks) return
    onLook(host, true)
    return () => onLook(host, false)
  }, [looks, host, onLook])
  const clock = useSecondsClock(now, (tasks?.length ?? 0) > 0)

  const made = (artifacts ?? []).filter((artifact) => isMadeBy(artifact, session))
  const madePanels = new Set(made.map((artifact) => paneId(artifactRef(host, artifact.id))))
  return {
    holds: {
      todos: work.todos,
      files: files.map((file) => ({ ...file, open: shown.files.has(spelled(wholePath(file.path, cwd))) })),
      allFiles: work.whole,
      artifacts: made.map((artifact) => ({
        id: artifact.id,
        title: artifact.title,
        version: artifact.version,
        isPublic: publicArtifacts.has(artifact.id),
        open: shown.artifacts.has(artifact.id)
      })),
      pages: pages.map((page) => ({ ...page, open: shown.pages.has(page.page) })),
      panels: panels.filter(({ panel }) => !madePanels.has(panel)),
      runs: runsOf({ session, commands, tasks, resources, clock, isOpen: (path) => shown.files.has(spelled(path)) }),
      children: capsules.filter(({ backend }) => backend !== null),
      asks: capsules.filter(({ state }) => state === 'waiting')
    },
    acts: {
      onAnswer,
      onOpenArtifact: (artifact) => {
        const version = made.find((each) => each.id === artifact)?.version
        if (version !== undefined) props.onOpenArtifact(host, id, { id: artifact, version })
      },
      onOpenPage: props.onOpenPage,
      onOpenPanel: props.onOpenPanel,
      onOpenPort: (holder, port) => props.onOpenPort(host, holder, port)
    },
    hidden: props.hidden,
    onOffered: useCallback((offered: boolean) => onOffered(host, id, offered), [onOffered, host, id])
  }
}

/** What a session's agent has in the background, followed while its chat is on show. */
function useTasks(host: string, session: number, isRunning: boolean): Tasks {
  const [tasks, setTasks] = useState<Tasks>(null)
  useEffect(() => {
    if (!isRunning) return
    const following = hostChats(host).follow('session:tasks', session, {
      snapshot: (state) => setTasks(state.tasks),
      event: (state) => setTasks(state.tasks),
      // A host from before it says none.
      refused: () => setTasks(null)
    })
    return () => {
      following.unsubscribe()
      setTasks(null)
    }
  }, [host, session, isRunning])
  return tasks
}
