import { type NavigationProp, type NavigatorScreenParams, useNavigation } from '@react-navigation/native'
import type { NativeStackScreenProps } from '@react-navigation/native-stack'
import type { PastSession } from '../history/past'
import type { PageAddress } from '../plugins/address'
import type { Params } from '../plugins/calls'
import type { PictureOf } from '../pictures/of'
import type { HostAddress, HostCode, HostId } from '../runtime/types'

export type TabParams = {
  Sessions: undefined
  Artifacts: undefined
  Plugins: undefined
  Settings: undefined
}

/** The pages. Every one but the tabs is pushed over the tab bar. */
export type RootParams = {
  Tabs: NavigatorScreenParams<TabParams> | undefined
  /**
   * One session among the pages of the one that started it: `sessionId` is its host's id for it, and `view` where it
   * opens, the chat by itself. `panel` is another of the pages that is on show in its place, by its key, and `version`
   * the one of an artifact there. `past` is one from History, until it is resumed. In `group` they are the pages of
   * all its sessions, and a null `sessionId` opens it on its first.
   */
  Session: {
    hostId: HostId
    sessionId: number | null
    group?: string | undefined
    view?: 'terminal' | undefined
    panel?: string | undefined
    version?: number | undefined
    past?: PastSession | undefined
  }
  /** The sessions that are over and can be resumed. */
  History: undefined
  /** One plain terminal: its host's number for it and when it started, which is not known yet of one just opened. */
  Terminal: { hostId: HostId; terminalId: number; startedAtMs?: number | null }
  /** What can be done with a plain terminal, in a sheet over its page or the list. */
  TerminalMenu: { hostId: HostId; terminalId: number; startedAtMs: number | null }
  /** Starts a session or a plain terminal, in a sheet: on `hostId`, with `message` in the box of a session it starts. */
  NewSession: { hostId: HostId; message: string } | undefined
  /** Makes a group, in a sheet, with one session picked where it is made for that one. `session` is its `thread`. */
  NewGroup: { hostId: HostId; session: string } | undefined
  /** What can be done with a group, in a sheet over its pages or the list. */
  GroupMenu: { hostId: HostId; group: string }
  /** What can be done with a session, in a sheet over its page or the list. */
  SessionMenu: { hostId: HostId; sessionId: number }
  /** Which keys a terminal has over the keyboard, in a sheet over it. */
  TerminalKeys: undefined
  /** Pictures of a session's chat, one to a page, from the one at `index`. */
  Pictures: { hostId: HostId; sessionId: number; pictures: readonly PictureOf[]; index: number }
  /** Where the pictures of a message come from, in a sheet over its session. */
  AddPictures: { hostId: HostId; sessionId: number }
  /**
   * One file or folder of a host by itself, by its whole path, from the line or the heading a link names on, or from its
   * end. `changes` opens it on what a session and those below it changed in it, by its path in that session's list.
   */
  File: {
    hostId: HostId
    path: string
    line?: number | undefined
    heading?: string | undefined
    atEnd?: boolean | undefined
    changes?: { sessionId: number; path: string } | undefined
  }
  /** What can be done with a plugin's page that a session is about, in a sheet over the session. */
  LinkMenu: { hostId: HostId; sessionId: number; link: string; title: string }
  /** The files a session and those below it changed. */
  ChangedFiles: { hostId: HostId; sessionId: number }
  /** One artifact: its newest version, or `version`. */
  Artifact: { hostId: HostId; artifact: string; version?: number | undefined }
  /** Which version of an artifact its page shows, in a sheet over it. `page` is where it is one of a session's pages. */
  ArtifactVersions: { hostId: HostId; artifact: string; shown: number; page?: { sessionId: number | null; group?: string | undefined; panel: string } }
  /** The links an artifact is shared by, in a sheet over its page. */
  ArtifactShare: { hostId: HostId; artifact: string }
  /** The order of the artifacts, in a sheet over them. */
  ArtifactOrder: undefined
  /** One page of a plugin: `params` and `title` are of one that another page opened. */
  Plugin: PageAddress & { params?: Params; title?: string | null }
  /** What can be done with a plugin's page, in a sheet over it: `page` names the one on the screen. */
  PluginMenu: PageAddress & { page: number; title: string; pinnable: boolean }
  /** What a plugin's page asks the user for, in a sheet over it. */
  PluginAsk: { hostId: HostId; requestId: string }
  /** Adds a host by a code. */
  AddHost: undefined
  /** Adds one by its SSH address. */
  AddHostByAddress: undefined
  /** A host being added, tried for the first time. */
  Connecting: { name: string; address: HostAddress } | { code: HostCode }
  Host: { hostId: HostId }
  EditHost: { hostId: HostId }
  /** Asks before a host is removed, in a sheet. */
  RemoveHost: { hostId: HostId }
  /** Offers speech to text on a host that has it off, in a sheet over its session. */
  Speech: { hostId: HostId }
  /** Asks before a host this phone reaches in no other way is reached from anywhere no more, in a sheet. */
  RouteOff: { hostId: HostId }
  /** What a host tells phones by default, in a sheet over the settings. */
  HostLevels: { hostId: HostId }
  Key: undefined
  /** The theme and the accent, in a sheet over the settings. */
  Appearance: undefined
}

export type PageProps<Page extends keyof RootParams> = NativeStackScreenProps<RootParams, Page>

/** The app's navigation, for what is not a page itself. */
export function useAppNavigation(): NavigationProp<RootParams> {
  return useNavigation<NavigationProp<RootParams>>()
}
