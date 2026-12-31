import { useEffect, type JSX } from 'react'
import { listedAgentNames, type EditorHighlight } from '@floti/core/types'
import { AgentPage } from '@floti/ui'
import { bridgeFor } from '../bridge'
import { HostLocalModels } from '../HostLocalModels'
import { useAgentDraft, type AgentDraftTarget, type AgentOutcome } from './useAgentDraft'
import { useAgentList } from './useAgentList'

export interface AgentPaneProps {
  host: string
  /** The host as the window names it, and whether it is on another computer. */
  hostName: string
  remote: boolean
  /** The page's key: what its draft is kept under while it is open. */
  tabKey: string
  target: AgentDraftTarget
  /** The host's profiles, by name; null when the window cannot list them. */
  profiles: readonly string[] | null
  onDirtyChange: (dirty: boolean) => void
  /** Whether the file as read is not an agent: its header marks it. */
  onBadChange: (bad: boolean) => void
  /** A save, a rename, a delete or a reload that the window acts on: the page, a toast. */
  onOutcome: (outcome: AgentOutcome) => void
  onCopy: (name: string) => void
  onDiscard: () => void
  /** Opens the New session dialog with the agent picked; null where the window cannot. */
  onStartSession: ((name: string) => void) | null
  /** Opens its host's Local models page. */
  onSetUpLocalModels: () => void
  /** Opens a program's sign-in on its host. */
  onConnectProvider: (program: string) => void
}

/** One agent page: its draft on its host, drawn by `AgentPage`. */
export function AgentPane(props: AgentPaneProps): JSX.Element {
  const { host, onDirtyChange, onBadChange } = props
  // The host's agents as listed now: the names a new name must not take, its
  // backends and its folder, for this page's own host whichever the view shows.
  const { listing } = useAgentList(host, true)
  const agent = useAgentDraft(host, props.tabKey, props.target, props.onOutcome)
  const { state, dirty } = agent
  const desktop = bridgeFor(host)
  const highlight = (path: string, source: string): Promise<EditorHighlight> =>
    desktop.invoke('editor:highlight', { path, source })

  useEffect(() => onDirtyChange(dirty), [dirty, onDirtyChange])
  const bad = (state.base?.problems.length ?? 0) > 0
  useEffect(() => onBadChange(bad), [bad, onBadChange])

  const taken = listing === null ? new Set<string>() : listedAgentNames(listing)
  const savedName = state.base?.name ?? null
  const copyOf = 'copyOf' in props.target ? props.target.copyOf : null

  if (state.loadError !== null && state.base === null && !('copyOf' in props.target && props.target.copyOf === null)) {
    return (
      <p data-agent-load-error className="m-0 px-6 py-4 text-body text-danger">
        {state.loadError}
      </p>
    )
  }
  if (!state.loaded) {
    return <p className="m-0 px-6 py-4 text-body text-fg-subtle">Reading the role…</p>
  }

  return (
    <div className="h-full min-h-0">
      <HostLocalModels host={host} onSetUp={props.onSetUpLocalModels} onConnect={props.onConnectProvider}>
        <AgentPage
          savedName={savedName}
          copyOf={copyOf}
          name={state.name}
          onNameChange={agent.setName}
          takenNames={taken}
          hostName={props.hostName}
          remote={props.remote}
          folder={listing?.folder ?? null}
          draft={state.draft}
          onDraftChange={agent.setDraft}
          dirty={dirty && savedName !== null}
          saving={state.saving}
          savedAt={state.savedAt}
          problems={state.problems}
          refusal={state.refusal}
          bad={bad}
          readError={state.base === null ? null : state.loadError}
          external={state.external === null ? null : { text: state.external.file?.text ?? null, at: state.external.at }}
          readOnly={listing?.readOnly ?? null}
          backends={listing?.backends ?? []}
          profiles={props.profiles}
          onHighlight={highlight}
          onSave={() => void agent.save()}
          onRevert={agent.revert}
          onDiscard={props.onDiscard}
          onCopy={() => props.onCopy(savedName ?? copyOf ?? '')}
          onDelete={() => void agent.remove()}
          onStartSession={
            props.onStartSession === null || savedName === null || (state.base?.problems.length ?? 0) > 0
              ? null
              : () => props.onStartSession?.(savedName)
          }
          onReload={() => void agent.reloadFromDisk()}
          onSaveMine={() => void agent.saveMine()}
        />
      </HostLocalModels>
    </div>
  )
}
