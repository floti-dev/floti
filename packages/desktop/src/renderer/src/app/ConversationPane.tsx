import { useEffect, useState, type JSX } from 'react'
import type { ArchivedConversation, ConversationRef, HistoryPrompt, HistorySession, LaunchAgents } from '@floti/core'
import { hostOf } from '@floti/core/types'
import { agentGone, ConversationReader, historySpan, type ConversationFamily } from '@floti/ui'
import { bridgeFor } from './bridge'
import { readable } from './errors'

/**
 * A conversation page's reads, on the page's own host: the archived
 * conversation, what was typed where the archive has none, and the children
 * and commands its sessions started. Read once when the page opens; an
 * archived conversation does not change. Keyed by its page, so another
 * conversation is another mount.
 */
export interface ConversationPaneProps {
  panel: ConversationRef
  /**
   * Resumes it on its host as `agent` (none when its agent is gone); resolves
   * to the sentence a refusal gave, or null. Null, and nothing started, while
   * another resume is in flight.
   */
  onResume: (panel: ConversationRef, agent: string | undefined) => Promise<string | null> | null
  /** Shows the session running this conversation now. */
  onShow: (panel: ConversationRef) => void
  /** A resume is in flight. */
  resuming: boolean
  /** Names it by hand, or clears the name; the page takes the new title. Resolves to the sentence a refusal gave, or null. */
  onRename: (panel: ConversationRef, name: string | null) => Promise<string | null>
  /** Absent where its folder cannot be shown from here. */
  onReveal?: ((path: string) => void) | undefined
  /** Opens a child's conversation as a page, on this page's host. */
  onReadChild: (panel: ConversationRef, child: HistorySession) => void
  /** Whether a conversation runs now on this page's host. */
  runsNow: (panel: ConversationRef, conversationId: string) => boolean
}

/** How many children and commands a parent's page lists, as History lists a parent's children. */
const FAMILY_LIMIT = 50

export function ConversationPane({
  panel,
  onResume,
  onShow,
  resuming,
  onRename,
  onReveal,
  onReadChild,
  runsNow
}: ConversationPaneProps): JSX.Element {
  const host = hostOf(panel)
  const [conversation, setConversation] = useState<ArchivedConversation | null | undefined>(undefined)
  const [prompts, setPrompts] = useState<HistoryPrompt[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [resumeError, setResumeError] = useState<string | null>(null)
  const [family, setFamily] = useState<ConversationFamily | null>(null)
  const [agents, setAgents] = useState<Pick<LaunchAgents, 'agents' | 'bad'> | null>(null)

  useEffect(() => {
    let live = true
    const desktop = bridgeFor(host)
    desktop.invoke('archive:conversation', { sessionId: panel.sessionId }).then(
      (answer) => {
        if (!live) return
        setConversation(answer)
        if (answer === null || answer.state !== 'archived') {
          desktop.invoke('history:prompts', { sessionId: panel.sessionId }).then(
            (typed) => live && setPrompts(typed),
            (err: unknown) => live && setError(readable(err))
          )
        }
      },
      (err: unknown) => live && setError(readable(err))
    )
    // Not known is not gone: a listing that could not be read sends the agent, and the host says if it is gone.
    desktop.invoke('agents:list').then(
      (listed) => live && setAgents(listed),
      () => undefined
    )
    desktop.invoke('history:sessions', { parent: panel.sessionId, limit: FAMILY_LIMIT }).then(
      (page) => live && setFamily({ children: page.sessions, commands: page.commands ?? [] }),
      (err: unknown) => live && setFamily({ error: readable(err) })
    )
    return () => {
      live = false
    }
  }, [host, panel.sessionId])

  const facts =
    conversation === null || conversation === undefined || conversation.firstAt === null || conversation.lastAt === null
      ? []
      : [historySpan(conversation.firstAt, conversation.lastAt)]

  return (
    <ConversationReader
      title={panel.title}
      agent={panel.agent}
      backend={panel.backend}
      project={panel.project}
      facts={facts}
      conversation={conversation}
      error={error}
      prompts={prompts}
      at={panel.at ?? null}
      find={panel.find}
      onResume={() => {
        // A resume composes its agent again from its file as it reads now, or
        // runs without it when the agent is gone, as History's Enter does.
        const started = onResume(panel, agentGone(panel.agent, agents) ? undefined : panel.agent)
        if (started === null) return
        setResumeError(null)
        void started.then(setResumeError)
      }}
      onShow={runsNow(panel, panel.sessionId) ? () => onShow(panel) : undefined}
      resuming={resuming}
      onRename={(name) => {
        setResumeError(null)
        void onRename(panel, name).then(setResumeError)
      }}
      onReveal={onReveal === undefined ? undefined : () => onReveal(panel.project)}
      resumeError={resumeError}
      family={family}
      onReadChild={(child) => onReadChild(panel, child)}
      childRuns={(child) => runsNow(panel, child.sessionId)}
    />
  )
}
