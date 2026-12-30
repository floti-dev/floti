import { useLayoutEffect, useRef, type JSX, type RefObject } from 'react'
import { downloadSize } from '@floti/core/speech'
import { Button } from '../Button'
import { DialogFooter, DialogHeader } from '../DialogParts'
import { MicIcon } from '../icons'
import { Overlay } from '../Overlay'

/** Its placed focus, which Chromium does not draw by itself. */
const FOCUSED = 'focus:outline-2 focus:outline-offset-2 focus:outline-accent'

function useFirst(): RefObject<HTMLButtonElement | null> {
  const ref = useRef<HTMLButtonElement>(null)
  useLayoutEffect(() => ref.current?.focus(), [])
  return ref
}

export interface TurnOnDialogProps {
  /** What is turned on, as its switch is called. */
  name: string
  /** How much is downloaded for it. */
  bytes: number
  onDownload: () => void
  onCancel: () => void
}

/** Before something is turned on whose model is not here. */
export function TurnOnDialog({ name, bytes, onDownload, onCancel }: TurnOnDialogProps): JSX.Element {
  const first = useFirst()
  const title = `Turn on ${name}`
  return (
    <Overlay aria-label={title} data-speech-dialog="on" className="max-w-[440px]" onDismiss={onCancel}>
      <DialogHeader icon={<MicIcon width={15} height={15} />} title={title} onClose={onCancel} />
      <p className="px-[22px] pt-2 pb-3 text-body text-fg-muted">This downloads the model ({downloadSize(bytes)}).</p>
      <DialogFooter>
        <Button kind="quiet" onClick={onCancel}>
          Cancel
        </Button>
        <Button ref={first} kind="main" className={FOCUSED} onClick={onDownload}>
          Download
        </Button>
      </DialogFooter>
    </Overlay>
  )
}

export interface TurnOffDialogProps {
  name: string
  /** How much is on the disk for it, and for what goes with it. */
  bytes: number
  /** Whether that is more than one model. */
  several: boolean
  /** Turns it off, and with `remove` deletes that. */
  onTurnOff: (remove: boolean) => void
  /** It stays on. */
  onClose: () => void
}

/** Before something is turned off whose model is here. */
export function TurnOffDialog({ name, bytes, several, onTurnOff, onClose }: TurnOffDialogProps): JSX.Element {
  const first = useFirst()
  const title = `Turn off ${name}`
  return (
    <Overlay aria-label={title} data-speech-dialog="off" className="max-w-[440px]" onDismiss={onClose}>
      <DialogHeader icon={<MicIcon width={15} height={15} />} title={title} onClose={onClose} />
      <p className="px-[22px] pt-2 pb-3 text-body text-fg-muted">{`Remove the ${several ? 'models' : 'model'} too? That frees ${downloadSize(bytes)}.`}</p>
      <DialogFooter>
        <Button ref={first} className={FOCUSED} onClick={() => onTurnOff(false)}>
          Keep
        </Button>
        <Button kind="danger" onClick={() => onTurnOff(true)}>
          Remove
        </Button>
      </DialogFooter>
    </Overlay>
  )
}
