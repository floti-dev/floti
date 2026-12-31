import { useEffect, useState, type JSX } from 'react'
import type { SessionDoing } from '@floti/core/types'
import { doingSays, lasting, troubleOf, type Outgoing } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { CheckIcon } from '../icons'
import { StateMark } from '../StateMark'
import { useChatWorld } from './context'
import { Attached } from './Pictures'
import { Bubble } from './Row'
import type { ChatStatus } from './types'

/** The messages on their way to the session, after what was said in it. */
export function Going({ items, live }: { items: readonly Outgoing[]; live: boolean }): JSX.Element[] {
  return items.map((item) => (
    <div key={item.key} data-going={item.standing} className="flex flex-col items-end gap-1.5 pt-[18px]">
      <Bubble
        pictures={
          item.pictures.length > 0 ? (
            <div className="flex gap-2 overflow-x-auto">
              {item.pictures.map((picture, index) => (
                <Attached key={picture.key} picture={picture} index={index} of={item.pictures.length} />
              ))}
            </div>
          ) : (
            // Sent from elsewhere, and not here to be shown until the chat has it.
            item.pictureCount > 0 && <p className="text-meta text-fg-muted">{item.pictureCount === 1 ? '1 picture' : `${String(item.pictureCount)} pictures`}</p>
          )
        }
      >
        {item.text === '' ? undefined : <span className="line-clamp-8">{item.text}</span>}
      </Bubble>
      <Stands item={item} live={live} />
    </div>
  ))
}

function Stands({ item, live }: { item: Outgoing; live: boolean }): JSX.Element {
  const { actions, toBox } = useChatWorld()
  const { key, standing, behindTyping, canSendNow, cancelling } = item
  if (standing === 'uploading' || standing === 'sending' || standing === 'queued' || standing === 'sent') {
    const queued = behindTyping ? 'Queued behind typing in the terminal' : 'Queued'
    return (
      <div className="flex min-h-6 items-center gap-1.5 text-meta text-fg-subtle">
        {standing === 'sent' && <CheckIcon width={12} height={12} />}
        <span role="status">{standing === 'sent' ? 'Sent' : standing === 'queued' ? queued : 'Sending'}</span>
        {canSendNow && live && (
          <Button kind="quiet" size="xs" onClick={() => actions.onSendNow(key)}>
            Send now
          </Button>
        )}
        {(standing === 'uploading' || (standing === 'queued' && live && !cancelling)) && (
          <Button
            kind="quiet"
            size="xs"
            onClick={() => {
              // Before it is there: by the time the host answers the user may be writing somewhere else.
              toBox()
              actions.onCancel(key)
            }}
          >
            Cancel
          </Button>
        )}
      </div>
    )
  }
  const { says, unsure } = troubleOf(item)
  return (
    <div className="flex flex-wrap items-center justify-end gap-x-2 gap-y-1">
      <span role="alert" className={cn('text-meta', unsure ? 'text-warn' : 'text-danger')}>
        {says}
      </span>
      <Button kind="quiet" size="xs" onClick={() => actions.onDismiss(key)}>
        Remove
      </Button>
      {item.again && (
        <Button size="xs" disabled={!live} onClick={() => actions.onSendAgain(key)}>
          Send again
        </Button>
      )}
    </div>
  )
}

/** What the session is doing, under what was said. */
export function StatusLine({ status }: { status: ChatStatus }): JSX.Element {
  if (status.state === 'working') {
    return status.doing === undefined ? <Working since={status.since} /> : <Before doing={status.doing} progress={status.progress} />
  }
  return (
    <p role="status" className="flex items-center gap-2 pt-[18px] text-secondary text-danger">
      <StateMark state="error" />
      <span className="min-w-0 break-words">{['Stopped on an error', status.says].filter(Boolean).join(': ')}</span>
    </p>
  )
}

/** What a local model does before it answers. Only the words are announced, not each step of the percentage. */
function Before({ doing, progress }: { doing: SessionDoing; progress: number | undefined }): JSX.Element {
  return (
    <p className="flex items-center gap-2.5 pt-[18px] text-secondary text-fg-muted">
      <BeforeRing share={doing.kind === 'readingMessage' && progress !== undefined ? progress / 100 : null} />
      <span role="status" className="min-w-0 truncate">
        {doingSays(doing)}
      </span>
      {doing.kind === 'readingMessage' && progress !== undefined && <span className="font-mono text-meta tabular-nums">{progress}%</span>}
    </p>
  )
}

/** Filled as far as the message is read, and where that is not known a quarter of it, turning. */
function BeforeRing({ share }: { share: number | null }): JSX.Element {
  const round = 2 * Math.PI * 6
  return (
    <svg
      viewBox="0 0 14 14"
      width={14}
      height={14}
      fill="none"
      strokeWidth="2"
      aria-hidden
      className={cn('shrink-0 text-fg', share === null && 'animate-spin motion-reduce:animate-none')}
    >
      <circle cx="7" cy="7" r="6" className="stroke-fill-strong" />
      <circle cx="7" cy="7" r="6" stroke="currentColor" strokeDasharray={`${String(round * (share ?? 0.25))} ${String(round)}`} transform="rotate(-90 7 7)" />
    </svg>
  )
}

function Working({ since }: { since: number | null }): JSX.Element {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1_000)
    return () => clearInterval(timer)
  }, [])
  return (
    <p className="flex items-center gap-2 pt-[18px] text-secondary text-fg-muted tabular-nums">
      <StateMark state="busy" className="animate-spin motion-reduce:animate-none" />
      <Facts facts={['Working', since === null ? null : lasting(now - since)]} className="gap-x-2" />
    </p>
  )
}
