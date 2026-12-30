import type { JSX } from 'react'
import { COPY_REFUSED, useCopyFeedback } from '../lib/copyFeedback'
import { buttonClass } from './Button'
import { DialogFooter, DialogHeader, DialogProblem, primaryButton } from './DialogParts'
import { CheckIcon, PhoneIcon } from './icons'
import { Overlay } from './Overlay'

/**
 * Settings > Computers & phones > Add phone: the code a phone's camera reads, and the
 * phone's name once it has come. Asking for the code, renewing it and ending
 * it are the caller's; this shows how that stands.
 */
export interface AddPhoneDialogProps {
  title: string
  /** The computer it is added to, by name. */
  computer: string
  /** The code, once a phone can come with it: its text, and the rows of its QR code, `1` for a dark module. */
  code: { text: string; rows: readonly string[] } | null
  /** Whether asking for the code turned on reaching the host from anywhere. */
  turnsOnReach: boolean
  /** Why no phone can be added now. */
  problem: string | null
  /** The phone that was added. */
  added: string | null
  /** Copies the code's text; resolves false when the clipboard refused it. */
  onCopy: (text: string) => Promise<boolean>
  onRetry: () => void
  onClose: () => void
}

export function AddPhoneDialog({
  title,
  computer,
  code,
  turnsOnReach,
  problem,
  added,
  onCopy,
  onRetry,
  onClose
}: AddPhoneDialogProps): JSX.Element {
  const [copy, pressCopy] = useCopyFeedback(() => (code === null ? Promise.resolve(false) : onCopy(code.text)))
  return (
    <Overlay aria-label={title} data-add-phone className="max-w-[400px]" onDismiss={onClose}>
      <DialogHeader icon={<PhoneIcon width={15} height={15} />} title={title} onClose={onClose} />
      <div className="min-h-0 overflow-y-auto px-[22px] pt-3 pb-4">
        {added !== null ? (
          <p role="status" data-add-phone-added className="flex items-center gap-2 py-6 text-body text-fg">
            <CheckIcon width={14} height={14} className="shrink-0 text-success" />
            <span className="min-w-0 break-words">{added} added</span>
          </p>
        ) : (
          <>
            {code !== null ? (
              <QrCode rows={code.rows} />
            ) : (
              problem === null && (
                <p role="status" className="grid min-h-[300px] place-items-center text-secondary text-fg-muted">
                  Connecting…
                </p>
              )
            )}
            {turnsOnReach && (
              <p data-add-phone-turns-on className="mt-3 text-secondary text-fg-muted">
                Adding a phone allows access to {computer} from any network.
              </p>
            )}
            {problem !== null && <DialogProblem>{problem}</DialogProblem>}
            {copy === 'refused' && <DialogProblem>{COPY_REFUSED}</DialogProblem>}
          </>
        )}
      </div>
      <DialogFooter>
        {added !== null ? (
          <button type="button" autoFocus onClick={onClose} className={primaryButton(true)}>
            Done
          </button>
        ) : code !== null ? (
          <button type="button" data-add-phone-copy onClick={pressCopy} className={primaryButton(true)}>
            {copy === 'copied' ? 'Copied' : 'Copy code'}
          </button>
        ) : problem !== null ? (
          <button type="button" onClick={onRetry} className={primaryButton(true)}>
            Try again
          </button>
        ) : (
          <button type="button" onClick={onClose} className={buttonClass('quiet')}>
            Cancel
          </button>
        )}
      </DialogFooter>
    </Overlay>
  )
}

/** The light modules a QR code needs around it. */
const MARGIN = 4
/** The widest the code is drawn, in pixels. */
const WIDEST = 340

/** Dark on white in every theme, as cameras expect it. */
function QrCode({ rows }: { rows: readonly string[] }): JSX.Element {
  const side = rows.length + 2 * MARGIN
  // Whole pixels to a module, so every one is as wide as the next.
  const size = side * Math.max(1, Math.floor(WIDEST / side))
  return (
    <svg
      role="img"
      aria-label="QR code"
      data-add-phone-qr
      viewBox={`0 0 ${side} ${side}`}
      width={size}
      height={size}
      shapeRendering="crispEdges"
      className="mx-auto h-auto max-w-full rounded-raised bg-qr-ground text-qr-ink"
    >
      <path d={darkModules(rows)} fill="currentColor" />
    </svg>
  )
}

/** One rectangle for each run of dark modules in a row. */
function darkModules(rows: readonly string[]): string {
  return rows
    .flatMap((row, y) =>
      [...row.matchAll(/1+/g)].map(
        (run) => `M${run.index + MARGIN} ${y + MARGIN}h${run[0].length}v1h-${run[0].length}z`
      )
    )
    .join('')
}
