import { useState, type JSX, type ReactNode } from 'react'
import type { LaunchAgents } from '@floti/core/types'
import { cn } from '../lib/cn'
import { useOwnWindow } from '../lib/ownWindow'
import { ROW_SELECTED } from '../lib/rows'
import { EmptyState } from './EmptyState'
import { AgentCardIcon, PlusIcon } from './icons'
import { Menu, type MenuEntry } from './Menu'
import { SidebarAction } from './Sidebar'

export interface AgentListProps {
  /** The host's agents as it lists them now; null while the first answer is on its way. */
  listing: LaunchAgents | null
  /** Why the list could not be read, as a sentence. */
  error: string | null
  /** The host, as the window names it ("This PC"). */
  hostName: string
  /** Whether the host is on another computer: its name is then machine data. */
  remote: boolean
  /** The agent or bad file whose page is in front, by name. */
  selected: string | null
  onOpen: (name: string) => void
  onAdd: (name: string) => void
  /** The empty state's New agent: the editor, on a blank agent. */
  onNew?: (() => void) | undefined
}

const SECTION = 'flex items-center gap-1.5 px-2.5 pt-4 pb-1 text-label text-fg-muted'
const ROW = 'flex w-full min-w-0 flex-col gap-px rounded-field px-2.5 py-[calc(var(--floti-row-y)+2px)] text-left transition-colors'
const REST = 'hover:bg-fill-faint active:bg-fill'

/**
 * The Agents view's list (DESIGN 5, the design's A4): the host's agents by
 * name, each with its first backend and its description; the files that are
 * not agents with the host's problem; and the shipped agents the folder lacks,
 * each with Add. A row carries nothing else: everything about an agent is on
 * its page. The foot names the folder and the host.
 */
export function AgentList({ listing, error, hostName, remote, selected, onOpen, onAdd, onNew }: AgentListProps): JSX.Element {
  if (listing === null) {
    return (
      <p data-agents-state className="px-3.5 py-2 text-secondary leading-relaxed text-fg-subtle">
        {error ?? 'Reading the roles…'}
      </p>
    )
  }
  return (
    <div data-agent-list className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-2">
        {error !== null && <p className="px-2.5 py-1.5 text-meta text-danger">{error}</p>}
        {listing.agents.length === 0 && (
          <EmptyState
            size="list"
            name="agents"
            icon={<AgentCardIcon width={18} height={18} />}
            title="No roles yet"
            // A folder Floti cannot write to takes no new agent; the foot says why.
            action={onNew === undefined || listing.readOnly !== null ? undefined : { label: 'New role', onClick: onNew }}
          >
            Instructions and permissions for a session.
          </EmptyState>
        )}
        <ul className="m-0 list-none p-0">
          {listing.agents.map((agent) => (
            <li key={agent.name}>
              <button
                type="button"
                data-agent-row={agent.name}
                aria-current={selected === agent.name ? 'page' : undefined}
                onClick={() => onOpen(agent.name)}
                className={cn(ROW, selected === agent.name ? ROW_SELECTED : REST)}
              >
                <span className="flex min-w-0 items-baseline gap-2">
                  <span className="min-w-0 flex-1 truncate text-strong text-fg">{agent.name}</span>
                  {(agent.listedBackends[0] ?? agent.backends[0]) !== undefined && (
                    <span className="shrink-0 font-mono text-meta text-fg-muted">
                      {agent.listedBackends[0] ?? agent.backends[0]}
                    </span>
                  )}
                </span>
                {agent.description !== '' && (
                  <span className="block truncate text-secondary text-fg-muted">{agent.description}</span>
                )}
              </button>
            </li>
          ))}
        </ul>
        {listing.bad.length > 0 && (
          <Section title="Not loaded" count={listing.bad.length}>
            {listing.bad.map((bad) => (
              <li key={bad.file}>
                <button
                  type="button"
                  data-bad-agent-row={bad.name}
                  aria-current={selected === bad.name ? 'page' : undefined}
                  onClick={() => onOpen(bad.name)}
                  className={cn(ROW, selected === bad.name ? ROW_SELECTED : REST)}
                >
                  <span className="block truncate font-mono text-meta text-fg">{bad.file}</span>
                  <span className="line-clamp-2 text-meta leading-snug text-danger">
                    {bad.problems[0]?.message ?? bad.problem}
                  </span>
                </button>
              </li>
            ))}
          </Section>
        )}
        {listing.shipped.length > 0 && (
          <Section title="Shipped with Floti" count={listing.shipped.length}>
            {listing.shipped.map((shipped) => (
              <li
                key={shipped.name}
                data-shipped-agent-row={shipped.name}
                className={cn(ROW, 'group focus-within:bg-fill-faint hover:bg-fill-faint')}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <span className="min-w-0 flex-1 truncate text-strong text-fg-muted">{shipped.name}</span>
                  {listing.readOnly === null && (
                    <button
                      type="button"
                      data-add-shipped={shipped.name}
                      onClick={() => onAdd(shipped.name)}
                      className="shrink-0 rounded-small bg-fill px-2 py-px text-meta text-fg opacity-0 transition-opacity group-hover:opacity-100 hover:bg-fill-strong focus-visible:opacity-100 active:bg-fill-pressed"
                    >
                      Add
                    </button>
                  )}
                </span>
                <span className="block truncate text-secondary text-fg-subtle">{shipped.description}</span>
              </li>
            ))}
          </Section>
        )}
      </div>
      <p data-agents-folder className="m-0 px-4 py-2.5 text-meta leading-relaxed text-fg-subtle">
        Files in <span className="font-mono break-all">{listing.folder}</span> on{' '}
        <span className={cn(remote && 'font-mono')}>{hostName}</span>.
        {listing.readOnly !== null && <span className="mt-1 block text-warn">{listing.readOnly}</span>}
      </p>
    </div>
  )
}

function Section({ title, count, children }: { title: string; count: number; children: ReactNode }): JSX.Element {
  return (
    <section>
      <h3 className={SECTION}>
        {title}
        <span className="font-normal text-fg-subtle tabular-nums">{count}</span>
      </h3>
      <ul className="m-0 list-none p-0">{children}</ul>
    </section>
  )
}

export interface NewAgentButtonProps {
  /** The agents a copy can be made of, by name. */
  agents: readonly string[]
  disabled: boolean
  onBlank: () => void
  onCopy: (name: string) => void
}

/** The + in the Agents header (the design's A11): a blank agent, or a copy of any agent. */
export function NewAgentButton({ agents, disabled, onBlank, onCopy }: NewAgentButtonProps): JSX.Element {
  const view = useOwnWindow()
  const [at, setAt] = useState<DOMRect | null>(null)
  const entries: MenuEntry[] = [
    { kind: 'item', id: 'blank', label: 'Blank role' },
    ...(agents.length === 0
      ? []
      : [
          { kind: 'heading', id: 'copies', label: 'Copy of' } as const,
          ...agents.map((name) => ({ kind: 'item', id: `copy:${name}`, label: name }) as const)
        ])
  ]
  return (
    <>
      <SidebarAction
        label="New role"
        data-new-agent
        disabled={disabled}
        onClick={() => setAt((open) => (open === null ? (view.document.activeElement?.getBoundingClientRect() ?? null) : null))}
      >
        <PlusIcon width={13} height={13} />
      </SidebarAction>
      {at !== null && (
        <Menu
          label="New role"
          entries={entries}
          at={{ below: at }}
          onDismiss={() => setAt(null)}
          onSelect={(id) => {
            setAt(null)
            if (id === 'blank') onBlank()
            else if (id.startsWith('copy:')) onCopy(id.slice('copy:'.length))
          }}
        />
      )}
    </>
  )
}
