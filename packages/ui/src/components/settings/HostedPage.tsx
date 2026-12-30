import type { JSX, ReactNode } from 'react'
import { ReachNotice, SettingsPage } from '../SettingsKit'
import type { SettingsSectionId } from '../SettingsSections'
import { hostOf, type SettingsPaneProps } from './data'

/** A page whose values the picked computer keeps, saying first why they are Unknown while it cannot be reached. */
export function HostedPage({
  data,
  section,
  aside,
  children
}: {
  data: SettingsPaneProps
  section: SettingsSectionId
  aside?: ReactNode | undefined
  children: ReactNode
}): JSX.Element {
  const host = hostOf(data)
  return (
    <SettingsPage section={section} data-settings-host={host.name} aside={aside}>
      {host.unknown?.kind === 'away' && <ReachNotice name={host.name} />}
      {children}
    </SettingsPage>
  )
}
