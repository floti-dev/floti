import type { JSX } from 'react'
import type { HostFlotiVerdict } from '@floti/core'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { EmptyState } from '../EmptyState'
import { RefreshIcon, ServerIcon } from '../icons'

/**
 * Why a host's link could not reach it: `reason` is a sentence naming the host
 * without its full stop ("Can’t reach build-box"); `lastLine` the last line
 * ssh, the command or floti wrote, unedited, where there is one. `retrying`
 * when Floti keeps trying by itself and Try again can help (the transport
 * failed, or floti was not found there); false where only the user can fix it
 * (a changed key, a floti too old or newer).
 */
export interface HostFailure {
  reason: string
  lastLine?: string | undefined
  retrying: boolean
}

/**
 * Where the window stands with a host, as the sidebar says it:
 *
 * - `connecting`: nothing heard from it yet, or retrying before it was ever
 *   live. `note` says why it waits, where there is more to say.
 * - `loading`: connected, and its sessions not listed yet.
 * - `updating`: this PC's host only: Floti is restarting it onto its own
 *   floti, which is newer; its sessions carry over and are listed once the
 *   new host answers.
 * - `waiting`: this PC's host only: it cannot be used (it refused this
 *   Floti, or could not be reached), which the window's one notice says;
 *   its sessions are listed by themselves once it answers.
 * - `unknown`: connected, and listing its sessions failed (`reason`): it says
 *   Unknown and offers Try again, never loading for ever.
 * - `live`: connected and listed. The only phase in which it may say it has
 *   nothing.
 * - `reconnecting`: its connection dropped after it was live. Its last rows
 *   stay, dimmed: its sessions still run there. `failure` is why its retries
 *   fail, once one has.
 * - `unreachable`: its link could not reach it, and it was never live in this
 *   run, or only the user can fix what stops it.
 */
export type HostPhase =
  | { kind: 'connecting'; note?: string | undefined }
  | { kind: 'loading' }
  | { kind: 'updating' }
  | { kind: 'waiting' }
  | { kind: 'unknown'; reason: string }
  | { kind: 'live' }
  | { kind: 'reconnecting'; failure?: HostFailure | undefined }
  | { kind: 'unreachable'; failure: HostFailure }

/** A start-up step of this PC's host before it answers (`SessionTreeProps.localHostStarting`). */
export type LocalStartupStep = 'preparing' | 'connecting' | 'starting'

/** Each phase's ring dot, the word said after the name, and that word's tone. */
const PHASE_LOOK: Record<HostPhase['kind'], { dot: string; word: string | null; tone: string }> = {
  connecting: { dot: 'border-fg-subtle', word: 'connecting', tone: 'text-fg-subtle' },
  loading: { dot: 'border-success', word: 'loading', tone: 'text-fg-subtle' },
  updating: { dot: 'border-fg-subtle', word: 'updating', tone: 'text-fg-subtle' },
  waiting: { dot: 'border-fg-subtle', word: 'waiting', tone: 'text-fg-subtle' },
  unknown: { dot: 'border-success', word: 'unknown', tone: 'text-warn' },
  live: { dot: 'border-success', word: null, tone: '' },
  reconnecting: { dot: 'border-warn', word: 'reconnecting', tone: 'text-warn' },
  unreachable: { dot: 'border-danger', word: 'unreachable', tone: 'text-danger' }
}

/** What that word says on hover. */
function phaseTitle(phase: HostPhase, name: string): string {
  switch (phase.kind) {
    case 'connecting':
      return phase.note === undefined ? `Connecting to ${name}` : `Connecting to ${name}: ${phase.note}`
    case 'loading':
      return `Connected to ${name}. Reading its sessions…`
    case 'updating':
      return `Updating the host on ${name}…`
    case 'waiting':
      return `Waiting for the host on ${name}`
    case 'unknown':
      return `Floti could not list the sessions on ${name}. ${phase.reason}`
    case 'live':
      return ''
    case 'reconnecting':
      return `Reconnecting to ${name}…${
        phase.failure === undefined ? '' : ` ${phase.failure.reason}.`
      }`
    case 'unreachable':
      return failureSentence(phase.failure)
  }
}

/** A failure's reason as a sentence. */
function failureSentence(failure: HostFailure): string {
  return `${failure.reason}.`
}

export interface HostLineProps {
  /** Its id in the `hosts` setting. */
  id: string
  name: string
  phase: HostPhase
  /** Its floti against this desktop's, or null when there is nothing to say. */
  floti: HostFlotiVerdict | null
  /** Its link tries at once rather than after its wait. */
  onReconnect: () => void
  /** Lists its sessions again. */
  onRelist: () => void
  /** Opens the update of its floti, which asks first. */
  onUpdateFloti: () => void
}

/**
 * A computer that is not live, or whose floti is not this desktop's: its
 * name, a word on how it stands, and what there is to say or do about it. One
 * that is live and current has no line, as its rows name it.
 */
export function HostLine({ id, name, phase, floti, onReconnect, onRelist, onUpdateFloti }: HostLineProps): JSX.Element | null {
  const look = PHASE_LOOK[phase.kind]
  if (phase.kind === 'live' && floti === null) return null
  return (
    <section aria-label={name} data-host-line={id} data-host-state={phase.kind}>
      <div className="mt-2 flex h-line items-center gap-2 px-2 text-label text-fg-muted">
        <span aria-hidden className={cn('size-[9px] shrink-0 rounded-full border-[1.6px]', look.dot)} />
        <span className="min-w-0 truncate font-mono text-[11.5px]">{name}</span>
        {floti !== null ? (
          <HostFlotiLabel name={name} floti={floti} onUpdate={floti.verdict === 'newer' ? undefined : onUpdateFloti} />
        ) : (
          <span data-host-phase-word className={cn('shrink-0 font-normal', look.tone)} title={phaseTitle(phase, name)}>
            {look.word}
          </span>
        )}
      </div>
      <PhaseLine phase={phase} name={name} id={id} onReconnect={onReconnect} onRelist={onRelist} />
    </section>
  )
}

/**
 * What a computer's line says about a floti that is not this desktop's, as the
 * Sessions page says it, with both versions in its tooltip. An older floti or
 * one too old is a button that starts its update in Settings > Hosts; a newer
 * one is updated by updating the desktop on this PC.
 */
function HostFlotiLabel({
  name,
  floti,
  onUpdate
}: {
  name: string
  floti: HostFlotiVerdict
  onUpdate: (() => void) | undefined
}): JSX.Element {
  const label =
    floti.verdict === 'tooOld' ? 'Host too old' : floti.verdict === 'older' ? 'Update available' : 'Host is newer'
  const said =
    floti.verdict === 'tooOld'
      ? 'The host is too old for this Floti desktop.'
      : floti.verdict === 'older'
        ? `The host runs ${floti.host}; this app includes ${floti.client}.`
        : 'The host is newer than this Floti desktop. Update Floti desktop.'
  if (onUpdate === undefined) {
    return (
      <span data-host-floti={floti.verdict} className="shrink-0 font-normal text-warn" title={said}>
        {label}
      </span>
    )
  }
  return (
    <button
      type="button"
      data-host-floti={floti.verdict}
      onClick={onUpdate}
      title={`${said} Press to update the host on ${name}.`}
      aria-label={`${label}: update the host on ${name}`}
      className="shrink-0 font-normal text-warn underline-offset-2 hover:underline"
    >
      {label}
    </button>
  )
}

/** The Try again of the Unknown pattern and of a host whose retries fail. */
function TryAgainButton({ onClick, className }: { onClick: () => void; className?: string }): JSX.Element {
  return (
    <Button size="sm" icon={<RefreshIcon width={14} height={14} />} onClick={onClick} className={className}>
      Try again
    </Button>
  )
}

/**
 * The line that says how a host stands while it is not live, all of it in
 * the plain `fg-subtle` of "Scanning…" (the link's last line in mono
 * 10.5px): a moment of waiting, not an empty state. Connecting, its sessions
 * loading, reconnecting, or that it can't be reached. Where its link's retries
 * fail it says why (a sentence naming the host, as every surface words it),
 * the line the link last wrote and, where Floti keeps trying, that it does and
 * Try again. A host whose sessions could not be listed says Unknown instead,
 * the empty-state pattern's "could not be read", with Try again listing them
 * again. Nothing once it is live.
 */
export function PhaseLine({
  phase,
  name,
  id,
  onReconnect,
  onRelist
}: {
  phase: HostPhase
  name: string
  id: string
  onReconnect?: (() => void) | undefined
  onRelist?: (() => void) | undefined
}): JSX.Element | null {
  const line = 'px-2 py-3 text-center text-secondary text-fg-subtle'
  switch (phase.kind) {
    case 'live':
      return null
    case 'connecting':
      return (
        <p data-host-phase="connecting" className={line}>
          Connecting to {name}&hellip;
          {phase.note !== undefined && <span className="block">{phase.note}</span>}
        </p>
      )
    case 'loading':
      return (
        <p data-host-phase="loading" className={line}>
          Loading sessions&hellip;
        </p>
      )
    case 'updating':
      return (
        <p data-host-phase="updating" className={line}>
          Updating the host on {name}&hellip;
        </p>
      )
    case 'waiting':
      return (
        <p data-host-phase="waiting" className={line}>
          Waiting for the host on {name}&hellip;
        </p>
      )
    case 'unknown':
      return (
        <div data-host-phase="unknown">
          <EmptyState
            name={`host-unlisted:${id}`}
            size="list"
            icon={<ServerIcon width={18} height={18} />}
            title="Unknown"
            actions={onRelist === undefined ? undefined : <TryAgainButton onClick={onRelist} />}
          >
            {`Floti could not list the sessions on ${name}. ${phase.reason}`}
          </EmptyState>
        </div>
      )
    case 'reconnecting':
      return (
        <div data-host-phase="reconnecting" className={cn(line, 'flex flex-col items-center gap-1')}>
          <p>Reconnecting to {name}&hellip;</p>
          {phase.failure !== undefined && (
            <FailureDetail failure={phase.failure} sentence={`${phase.failure.reason}.`} onReconnect={onReconnect} />
          )}
        </div>
      )
    case 'unreachable':
      return (
        <div data-host-phase="unreachable" className={cn(line, 'flex flex-col items-center gap-1')}>
          <FailureDetail failure={phase.failure} sentence={failureSentence(phase.failure)} onReconnect={onReconnect} />
        </div>
      )
  }
}

/** Why a host's link fails, the line it last wrote, and Try again where Floti keeps trying. */
function FailureDetail({
  failure,
  sentence,
  onReconnect
}: {
  failure: HostFailure
  sentence: string
  onReconnect: (() => void) | undefined
}): JSX.Element {
  return (
    <>
      <p data-host-reason>{sentence}</p>
      {failure.lastLine !== undefined && failure.lastLine !== '' && (
        <p data-host-last-line className="font-mono text-[11px] break-all select-text">
          {failure.lastLine}
        </p>
      )}
      {failure.retrying && onReconnect !== undefined && <TryAgainButton onClick={onReconnect} className="mt-1" />}
    </>
  )
}
