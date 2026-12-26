import type { JSX } from 'react'
import { useEffect, useRef } from 'react'
import { Button } from './Button'
import { Overlay } from './Overlay'

export interface DeleteProfileDialogProps {
  /** The profile's name, as the question names it. */
  name: string
  onConfirm: () => void
  onCancel: () => void
}

/** What the question says under the name, wherever a profile is deleted from. */
const DELETE_PROFILE_DETAIL = 'This cannot be undone.'

/**
 * The question before a profile is deleted.
 *
 * A profile is a small thing, but it is one the user assembled by hand in a
 * form, there is no undo, and the button that asks for this sits on a row
 * that shows its actions on hover, beside the one that edits. So it asks, and
 * the sentence offers the export, because that is the answer to "I wanted to
 * keep that".
 *
 * Cancel holds the focus and is what Enter presses; Escape and the scrim mean
 * no as well. Deleting is its own button, chosen on purpose.
 */
export function DeleteProfileDialog({ name, onConfirm, onCancel }: DeleteProfileDialogProps): JSX.Element {
  const cancelRef = useRef<HTMLButtonElement>(null)
  const message = `Delete “${name}”?`

  useEffect(() => {
    cancelRef.current?.focus()
  }, [])

  return (
    <Overlay
      role="alertdialog"
      aria-label={message}
      data-delete-profile
      className="max-w-[440px]"
      onDismiss={onCancel}
    >
      <div className="flex flex-col gap-2.5 px-[22px] pt-5 pb-[18px]">
        <h2 className="text-title text-fg">{message}</h2>
        <p className="text-body text-fg-muted">{DELETE_PROFILE_DETAIL}</p>
        <footer className="mt-2 flex shrink-0 items-center justify-end gap-2">
          <Button
            kind="quiet"
            ref={cancelRef}
            data-delete-profile-cancel
            onClick={onCancel}
            // `:focus`, not the global `:focus-visible`: focus is placed here by
            // script when the dialog opens, Chromium does not count that as visible
            // focus, and the button Enter would press has to look like it.
            className="focus:outline-2 focus:outline-offset-2 focus:outline-accent"
          >
            Cancel
          </Button>
          <Button kind="danger" data-delete-profile-confirm onClick={onConfirm}>
            Delete profile
          </Button>
        </footer>
      </div>
    </Overlay>
  )
}
