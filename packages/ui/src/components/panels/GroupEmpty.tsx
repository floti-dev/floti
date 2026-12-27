import { useRef, useState, type JSX } from 'react'
import { Button } from '../Button'
import { BackendIcon, PlusIcon } from '../icons'
import { ListRow } from '../ListRow'
import type { EndedSession } from './groupWords'
import { PanelMenu } from './PanelMenu'
import type { BesideEntry, BesideKind } from './types'

export interface GroupEmptyProps {
  /** Its sessions that ended, to resume. */
  ended: readonly EndedSession[]
  /** One is being resumed, and no other can be meanwhile. */
  resuming: boolean
  onResume: (panel: number) => void
  beside: { entries: readonly BesideEntry[]; onOpen: (kind: BesideKind, anchor: HTMLElement) => void }
}

/** A group with no panel to show: the sessions it had, to resume, and what can be added. */
export function GroupEmpty({ ended, resuming, onResume, beside }: GroupEmptyProps): JSX.Element {
  const addRef = useRef<HTMLButtonElement>(null)
  const [at, setAt] = useState<DOMRect | null>(null)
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
        <Button
          ref={addRef}
          icon={<PlusIcon width={13} height={13} />}
          aria-haspopup="menu"
          onClick={(event) => {
            const box = event.currentTarget.getBoundingClientRect()
            setAt((was) => (was === null ? box : null))
          }}
        >
          Add panel
        </Button>
      </section>
      {at !== null && (
        <PanelMenu
          label="Add panel"
          entries={beside.entries}
          at={{ below: at }}
          anchorRef={addRef}
          onOpen={(kind) => addRef.current !== null && beside.onOpen(kind, addRef.current)}
          onDismiss={() => setAt(null)}
        />
      )}
    </div>
  )
}
