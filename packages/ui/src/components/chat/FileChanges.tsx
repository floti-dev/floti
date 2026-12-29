import type { JSX } from 'react'
import { pathOf, type FileEditsView } from '@floti/core/chat'
import { formatMoment } from '../../lib/time'
import { Button } from '../Button'
import { Counts, Diff } from './Diff'
import { timeOf } from './time'

export interface FileChangesProps {
  view: FileEditsView
  onEarlier: () => void
}

/** What sessions changed in one file: each edit as its diff, the latest first (DESIGN.md 5e). */
export function FileChanges({ view: { edits, state, hasEarlier, readsEarlier, lost, trouble }, onEarlier }: FileChangesProps): JSX.Element {
  return (
    <div aria-label="Changes" role="region" tabIndex={0} className="h-full overflow-y-auto pb-4 text-fg">
      {state === 'reading' && (
        <p role="status" className="px-5 py-4 text-secondary text-fg-subtle">
          Reading…
        </p>
      )}
      {trouble !== null && (
        <p role="status" className="px-5 py-4 text-secondary text-danger">
          {trouble}
        </p>
      )}
      <ol className="m-0 flex list-none flex-col divide-y divide-border p-0">
        {edits.map(({ id, at, session, edit }) => (
          <li key={id} className="px-2 py-2">
            <h3 className="m-0 flex min-h-7 items-center gap-2.5 px-3">
              <span className="truncate text-heading">{session}</span>
              <time dateTime={new Date(at).toISOString()} title={formatMoment(at)} className="shrink-0 text-meta text-fg-muted tabular-nums">
                {timeOf(at)}
              </time>
              <span className="ml-auto">
                <Counts added={edit.added} removed={edit.removed} />
              </span>
            </h3>
            {edit.movedTo !== undefined && <p className="m-0 px-3 font-mono text-code break-all text-fg-muted">{pathOf(edit, null)}</p>}
            <Diff id={id} edit={edit} />
          </li>
        ))}
      </ol>
      {state === 'ready' && lost > 0 && (
        <p className="px-5 py-2 text-secondary text-fg-muted">{lost === 1 ? '1 change is' : `${String(lost)} changes are`} no longer recorded.</p>
      )}
      {hasEarlier && (
        <Button kind="quiet" size="xs" className="mx-3 mt-1" disabled={readsEarlier} onClick={onEarlier}>
          Show earlier changes
        </Button>
      )}
    </div>
  )
}
