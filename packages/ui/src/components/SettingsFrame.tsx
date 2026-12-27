import { useState, type JSX, type ReactNode } from 'react'
import { cn } from '../lib/cn'
import { PaneBack } from './PaneBack'
import { SettingsSections, type SettingsSectionsProps } from './SettingsSections'

export interface SettingsFrameProps extends SettingsSectionsProps {
  /** The section picked. */
  children: ReactNode
}

/** Settings whole: its sections and the one picked, beside each other or, in a narrow pane, one at a time. */
export function SettingsFrame({ children, onSelect, ...sections }: SettingsFrameProps): JSX.Element {
  const [isListing, setIsListing] = useState(false)
  return (
    <div className="@container h-full">
      <div className="flex h-full">
        <div
          className={cn(
            'shrink-0 overflow-y-auto border-border @[640px]:block @[640px]:w-56 @[640px]:border-r',
            isListing ? 'w-full' : 'hidden'
          )}
        >
          <SettingsSections
            {...sections}
            onSelect={(section) => {
              setIsListing(false)
              onSelect(section)
            }}
          />
        </div>
        <div className={cn('min-w-0 flex-1 flex-col @[640px]:flex', isListing ? 'hidden' : 'flex')}>
          <div className="@[640px]:hidden">
            <PaneBack label="Sections" onBack={() => setIsListing(true)} />
          </div>
          <div className="min-h-0 flex-1">{children}</div>
        </div>
      </div>
    </div>
  )
}
