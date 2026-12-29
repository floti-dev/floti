import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { filesOf, wholePath, type ChangedFile, type ConversationWork, type PluginLink } from '@floti/core/chat'
import { pluginTabId, type KeptArtifact, type PluginParams, type SessionRecord, type SessionResources } from '@floti/core/types'
import type { ChatProps, PageCapsule, SideFile } from '@floti/ui'
import { bridgeFor, hostChats } from '../bridge'
import { sessionChats } from '../chat/useSessionChat'
import { isMadeBy, spelled } from '../sessionOwners'
import { useSecondsClock } from '../sessionView'
import type { ShownPanels } from './shownPanels'
import { runsOf, type Tasks } from './sideRuns'
import { useCapsules, type CapsulesFrom } from './useCapsules'
import { useChangedFiles, type Changed } from './useChangedFiles'

export interface SessionSideOf extends CapsulesFrom {
  session: SessionRecord
  /** The pages its host keeps, or undefined while that is not known. */
  artifacts: readonly KeptArtifact[] | undefined
  /** Which of those anybody who has the link can open. */
  publicArtifacts: ReadonlySet<string>
  /** Every web page it drives, but for one with a panel somewhere else. */
  pages: readonly PageCapsule[]
  /** The plugin pages it and those below it are about. */
  links: readonly PluginLink[]
  /** A plugin's icon as an address, or null for one that has none. */
  iconOf: (host: string, plugin: string) => string | null
  shown: ShownPanels
  /** What each session of its host holds, while somebody looks (`onLook`). */
  resources: ReadonlyMap<number, SessionResources>
  /** Has the host look which ports its sessions hold, until it is told to stop. */
  onLook: (host: string, on: boolean) => void
  hidden: boolean
  /** Its chat has a side to hide or show, or no longer. */
  onOffered: (host: string, session: number, offered: boolean) => void
  onOpenArtifact: (host: string, session: number, artifact: { id: string; version: number }) => void
  /** Shows what the session and those below it changed in a file. */
  onOpenEdits: (host: string, session: SessionRecord, file: ChangedFile) => void
  onOpenPage: (page: number) => void
  onOpenPort: (host: string, session: number, port: number) => void
  onOpenLinked: (link: string) => void
  onTrouble: (why: string) => void
}

/** What a session has beside its conversation, for its chat to draw. */
export function useSessionSide(props: SessionSideOf): NonNullable<ChatProps['side']> {
  const { host, session, artifacts, publicArtifacts, pages, links, iconOf, shown, resources, onLook, onOffered, now } = props
  const { id, cwd } = session
  const { capsules, onAnswer } = useCapsules(props)
  const { conversation } = sessionChats.of(host, id)
  const work = useSyncExternalStore(conversation.work.subscribe, conversation.work.get)
  const changed = useChangedFiles(host, id)
  const { files, allFiles, unread } = useMemo(() => sideFiles(changed, work, cwd, shown.files), [changed, work, cwd, shown.files])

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
  return {
    holds: {
      todos: work.todos,
      files,
      allFiles,
      unread,
      artifacts: made.map((artifact) => ({
        id: artifact.id,
        title: artifact.title,
        version: artifact.version,
        isPublic: publicArtifacts.has(artifact.id),
        open: shown.artifacts.has(artifact.id)
      })),
      pages: pages.map((page) => ({ ...page, open: shown.pages.has(page.page) })),
      linked: links.map(({ id: link, plugin, tab, params, title, note, child }) => ({
        id: link,
        title,
        note: note ?? null,
        child: child ?? null,
        picture: iconOf(host, plugin),
        open: shown.plugins.has(pluginTabId(plugin, tab, params as PluginParams))
      })),
      runs: runsOf({ session, commands, tasks, resources, clock, isOpen: (path) => shown.files.has(spelled(path)) }),
      children: capsules.filter(({ backend }) => backend !== null),
      asks: capsules.filter(({ state }) => state === 'waiting')
    },
    acts: {
      onAnswer,
      onOpenEdits: (key) => {
        const file = changed.of === 'list' ? changed.files.find(({ path }) => path === key) : undefined
        if (file !== undefined) props.onOpenEdits(host, session, file)
      },
      onOpenArtifact: (artifact) => {
        const version = made.find((each) => each.id === artifact)?.version
        if (version !== undefined) props.onOpenArtifact(host, id, { id: artifact, version })
      },
      onOpenPage: props.onOpenPage,
      onOpenPort: (holder, port) => props.onOpenPort(host, holder, port),
      onOpenLinked: props.onOpenLinked,
      onTakeLinked: (link) => {
        bridgeFor(host)
          .invoke('session:takeLink', { hostSessionId: id, id: link })
          .catch((error: unknown) => props.onTrouble(error instanceof Error ? error.message : String(error)))
      }
    },
    hidden: props.hidden,
    onOffered: useCallback((offered: boolean) => onOffered(host, id, offered), [onOffered, host, id])
  }
}

/** The files as the side lists them: the host's own list, or from an older host those the conversation tells of. */
export function sideFiles(
  changed: Changed,
  work: ConversationWork,
  cwd: string,
  shown: ReadonlySet<string>
): { files: readonly SideFile[]; allFiles: boolean; unread: number } {
  switch (changed.of) {
    case 'none':
      return { files: [], allFiles: false, unread: 0 }
    case 'list':
      return {
        files: changed.files.map(({ path, name, file, added, removed, deleted, child }) => ({
          key: path,
          path: name,
          added,
          removed,
          deleted,
          child: child ?? null,
          hasEdits: true,
          open: shown.has(spelled(file ?? path))
        })),
        allFiles: changed.whole && changed.unread === 0,
        unread: changed.unread
      }
    case 'unserved':
      return {
        files: filesOf(work.edits, cwd).map((file) => {
          const key = wholePath(file.path, cwd)
          return { ...file, key, child: null, hasEdits: false, open: shown.has(spelled(key)) }
        }),
        allFiles: work.whole,
        unread: 0
      }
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
