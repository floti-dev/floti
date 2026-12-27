import type { JSX } from 'react'
import { Button } from '../Button'
import { BackendIcon, PlusIcon } from '../icons'
import { ListRow } from '../ListRow'
import type { EndedSession } from './groupWords'

export interface GroupEmptyProps {
  /** Its sessions that ended, to resume. */
  ended: readonly EndedSession[]
  /** One is being resumed, and no other can be meanwhile. */
  resuming: boolean
  onResume: (panel: number) => void
  /** Asks what to add to it. */
  onAdd: () => void
}

/** A group with no panel to show: the sessions it had, to resume, and what can be added. */
export function GroupEmpty({ ended, resuming, onResume, onAdd }: GroupEmptyProps): JSX.Element {
  return (
    <div data-group-empty className="flex h-full flex-col items-center overflow-y-auto p-6">
      <section aria-label="Group" className="my-auto flex w-full max-w-[340px] flex-col items-center gap-4">
        <h3 className="text-strong text-fg">{ended.length === 0 ? 'No panels yet' : 'Ended sessions'}</h3>
        {ended.length > 0 && (
          <ul className="m-0 flex w-full list-none flex-col p-0">
            {ended.map(({ panel, name, backend }) => (
              <li key={panel}>
                <ListRow
                  lead={<BackendIcon backend={backend} width={16} height={16} />}
                  title={name}
                  trailing="Resume"
                  tip={name}
                  aria-label={`Resume ${name}`}
                  disabled={resuming}
                  onClick={() => onResume(panel)}
                />
              </li>
            ))}
          </ul>
        )}
        <Button icon={<PlusIcon width={13} height={13} />} aria-haspopup="dialog" onClick={onAdd}>
          Add panel
        </Button>
      </section>
    </div>
  )
}
