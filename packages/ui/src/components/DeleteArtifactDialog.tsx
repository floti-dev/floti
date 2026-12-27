import type { JSX } from 'react'
import { useEffect, useRef, useState } from 'react'
import { Button } from './Button'
import { Overlay } from './Overlay'

export interface DeleteArtifactDialogProps {
  title: string
  /** Resolves to why it was not deleted, or null once it is. */
  onConfirm: () => Promise<string | null>
  onCancel: () => void
}

/** The question before an artifact goes with every version it has. Cancel has the focus. */
export function DeleteArtifactDialog({ title, onConfirm, onCancel }: DeleteArtifactDialogProps): JSX.Element {
  const cancelRef = useRef<HTMLButtonElement>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const message = `Delete “${title}”?`
  useEffect(() => {
    cancelRef.current?.focus()
  }, [])
  const confirm = async (): Promise<void> => {
    setBusy(true)
    const why = await onConfirm()
    setBusy(false)
    if (why === null) onCancel()
    else setProblem(why)
  }
  return (
    <Overlay role="alertdialog" aria-label={message} data-delete-artifact className="max-w-[440px]" onDismiss={onCancel}>
      <div className="flex flex-col gap-2.5 px-[22px] pt-5 pb-[18px]">
        <h2 className="text-title break-words text-fg">{message}</h2>
        <p className="text-body text-fg-muted">Every version is deleted. This cannot be undone.</p>
        {problem !== null && (
          <p role="alert" className="text-secondary text-danger">
            {problem}
          </p>
        )}
        <footer className="mt-2 flex shrink-0 items-center justify-end gap-2">
          <Button
            kind="quiet"
            ref={cancelRef}
            onClick={onCancel}
            // Placed here by script, which Chromium does not draw as visible focus.
            className="focus:outline-2 focus:outline-offset-2 focus:outline-accent"
          >
            Cancel
          </Button>
          <Button kind="danger" disabled={busy} onClick={() => void confirm()}>
            Delete artifact
          </Button>
        </footer>
      </div>
    </Overlay>
  )
}
