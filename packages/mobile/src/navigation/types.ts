import { type NavigationProp, type NavigatorScreenParams, useNavigation } from '@react-navigation/native'
import type { NativeStackScreenProps } from '@react-navigation/native-stack'
import type { HostAddress, HostId } from '../runtime/types'

export type TabParams = {
  Sessions: undefined
  Settings: undefined
}

/** The pages. Every one but the tabs is pushed over the tab bar. */
export type RootParams = {
  Tabs: NavigatorScreenParams<TabParams> | undefined
  /** One session: `sessionId` is its host's id for it. */
  Session: { hostId: HostId; sessionId: number }
  /** Starts a session, in a sheet. */
  NewSession: undefined
  /** What can be done with a session, in a sheet over its page. */
  SessionMenu: { hostId: HostId; sessionId: number }
  AddHost: undefined
  /** A host being added, tried for the first time. */
  Connecting: { name: string; address: HostAddress }
  Host: { hostId: HostId }
  EditHost: { hostId: HostId }
  /** Asks before a host is removed, in a sheet. */
  RemoveHost: { hostId: HostId }
  Key: undefined
}

export type PageProps<Page extends keyof RootParams> = NativeStackScreenProps<RootParams, Page>

/** The app's navigation, for what is not a page itself. */
export function useAppNavigation(): NavigationProp<RootParams> {
  return useNavigation<NavigationProp<RootParams>>()
}
