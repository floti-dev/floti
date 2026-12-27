import type { JSX, RefObject } from 'react'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { cn } from '../lib/cn'
import { useOwnWindow } from '../lib/ownWindow'
import { usePopup } from '../lib/popup'
import { Button } from './Button'

export interface AskForChangesProps {
  /** Where the button that opened it stands, or null while it is closed. */
  at: DOMRect | null
  anchorRef: RefObject<HTMLButtonElement | null>
  /** Who gets it, as a short label: "To CI cache". */
  whom: string
  /** Resolves to why it was not sent, or null. `leave` closes this while it is on its way; what was written stays until it is sent. */
  onSend: (text: string, leave: () => void) => Promise<string | null>
  onDismiss: () => void
}

/** What to change in an artifact, written under the button that asks. What was written stays until it is sent. */
export function AskForChanges({ at, ...rest }: AskForChangesProps): JSX.Element | null {
  const [text, setText] = useState('')
  return at === null ? null : <Asking {...rest} at={at} text={text} onText={setText} />
}

interface AskingProps extends Omit<AskForChangesProps, 'at'> {
  at: DOMRect
  text: string
  onText: (text: string) => void
}

function Asking({ at, anchorRef, whom, onSend, onDismiss, text, onText }: AskingProps): JSX.Element {
  const view = useOwnWindow()
  const ref = useRef<HTMLFormElement>(null)
  const fieldRef = useRef<HTMLTextAreaElement>(null)
  const [below] = useState({ below: at })
  const place = usePopup({ ref, at: below, anchorRef, onDismiss })
  const [sending, setSending] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const placed = place !== null
  useEffect(() => {
    // Hidden until it is placed, and a hidden field takes no focus.
    if (placed) fieldRef.current?.focus()
  }, [placed])

  const send = async (): Promise<void> => {
    const wanted = text.trim()
    if (wanted === '' || sending) return
    setSending(true)
    setProblem(null)
    const why = await onSend(wanted, onDismiss)
    setSending(false)
    if (why !== null) {
      setProblem(why)
      return
    }
    onText('')
    onDismiss()
  }

  return createPortal(
    <form
      ref={ref}
      role="dialog"
      aria-label="Ask for changes"
      data-ask-for-changes
      style={place ?? { left: 0, top: 0 }}
      className={cn('popup fixed z-50 flex w-[360px] max-w-[calc(100vw-16px)] flex-col gap-2 p-3', !placed && 'invisible')}
      onSubmit={(event) => {
        event.preventDefault()
        void send()
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.stopPropagation()
          onDismiss()
          anchorRef.current?.focus()
        } else if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing && event.target === fieldRef.current) {
          event.preventDefault()
          void send()
        }
      }}
    >
      <textarea
        ref={fieldRef}
        aria-label="What to change"
        placeholder="What to change"
        rows={4}
        value={text}
        disabled={sending}
        onChange={(event) => onText(event.target.value)}
        className="field w-full resize-none px-2.5 py-2 text-[13px] select-text focus:outline-none"
      />
      {problem !== null && (
        <p role="alert" className="text-meta text-danger">
          {problem}
        </p>
      )}
      <div className="flex items-center gap-2">
        <span title={whom} className="min-w-0 flex-1 truncate text-secondary text-fg-muted">
          {whom}
        </span>
        <Button type="submit" kind="main" size="sm" disabled={sending || text.trim() === ''}>
          {sending ? 'Sending…' : 'Send'}
        </Button>
      </div>
    </form>,
    view.document.body
  )
}
