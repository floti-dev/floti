import { useMemo, useState, type JSX, type ReactNode } from 'react'
import { cn } from '../lib/cn'
import { Button } from './Button'
import type { HostChoice } from './HostSwitch'
import { IconButton } from './IconButton'
import { BackIcon, CloseIcon, GearIcon } from './icons'
import { SettingsPlaceContext, type SettingsPlace } from './settings/place'
import { SettingsSections, type SettingsSectionsProps } from './SettingsSections'

export interface SettingsFrameProps extends SettingsSectionsProps {
  /** The computers to pick from, while there is more than one. */
  choice?: HostChoice | undefined
  /** Closes Settings as a page over the panels, which then has a header. A panel has its own. */
  onClose?: (() => void) | undefined
  /** The page picked. */
  children: ReactNode
}

/** Settings whole: its pages and the one picked, beside each other or, in a narrow panel, one at a time. */
export function SettingsFrame({ children, onSelect, choice, onClose, ...sections }: SettingsFrameProps): JSX.Element {
  const [isListing, setIsListing] = useState(false)
  const place = useMemo<SettingsPlace>(() => ({ choice, onOpen: onSelect }), [choice, onSelect])
  return (
    <div className="@container flex h-full flex-col">
      {onClose !== undefined && (
        <header
          data-page-header
          className="flex h-[calc(var(--floti-strip)+12px)] shrink-0 items-center gap-2.5 border-b border-border pr-2 pl-4 text-fg"
        >
          <span className="flex w-[197px] shrink-0 items-center gap-2.5">
            <GearIcon width={17} height={17} />
            <h1 className="text-heading">Settings</h1>
          </span>
          <span className="flex-1" />
          <IconButton label="Close Settings" title="Close" size="sm" onClick={onClose}>
            <CloseIcon width={14} height={14} />
          </IconButton>
        </header>
      )}
      <div className="flex min-h-0 flex-1">
        <div
          className={cn(
            'shrink-0 overflow-y-auto border-border @[640px]:block @[640px]:w-[195px] @[640px]:border-r',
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
          <div className="shrink-0 px-5 pt-2 @[640px]:hidden">
            <Button kind="quiet" size="sm" data-pane-back icon={<BackIcon width={14} height={14} />} onClick={() => setIsListing(true)}>
              Sections
            </Button>
          </div>
          <div className="min-h-0 flex-1">
            <SettingsPlaceContext.Provider value={place}>{children}</SettingsPlaceContext.Provider>
          </div>
        </div>
      </div>
    </div>
  )
}
