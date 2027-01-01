import { BROWSER_SEARCH_ENGINES, browserSearchName, type BrowserSearch } from './browser/reach'
import { DEFAULT_NEXT_SESSION_KEY, DEFAULT_PANEL_KEY, DEFAULT_PREVIOUS_SESSION_KEY, isPanelKey, isSessionKey, MAC_PANEL_KEY } from './panelKey'
import { DEFAULT_SPEECH_KEY, isSpeechKey, MAC_SPEECH_KEY } from './speechKey'
import { GREY_MESSAGES, THEME_ID_MAX_LENGTH, THEME_ID_PATTERN } from './theme/themes'
import {
  AGENT_CHILDREN_PER_PARENT,
  BACKEND_ID_PATTERN,
  backendName,
  AGENT_COMMANDS_PER_PARENT,
  AGENT_DEPTH,
  AGENT_SESSIONS_PER_HOST,
  AGENT_STARTS_PER_PARENT,
  CORNER_RADIUS,
  DEFAULT_SETTINGS,
  LOCAL_MODEL_FOLDERS_MAX,
  LOCAL_MODEL_MEMORY,
  LOCAL_MODEL_SERVERS_MAX,
  NOTIFY_LEVEL_LABELS,
  NOTIFY_LEVELS,
  PANE_GAP,
  PLAIN_BACKEND,
  PINNED_PROJECTS_MAX,
  REACH_SSH_PORT,
  SPEECH_WORDS,
  quitChoice,
  SESSION_VIEWS,
  TERMINAL_FONT_SIZE,
  TERMINAL_SCROLLBACK,
  TRANSCRIPT_ARCHIVE_BYTES,
  type AppSettings,
  type NotifyLevel,
  type SessionView,
  type SpeechWord
} from './types'

/**
 * Every setting the Settings page shows, described once: its label, what it
 * does, the section it sits in, the values it takes, its default, and whether
 * it is kept per host.
 *
 * Settings draws its labels and hints from here, and a session reads and
 * changes settings by it (`desktop_settings`, `desktop_set`), so the page and
 * the tools cannot drift apart. A test ties each entry's values to its
 * validator in `store/settings.ts`, which the window cannot import (it reaches
 * node), so `settingValueProblem` here checks a value as the validator would
 * before anything is written.
 *
 * What Floti remembers rather than what anyone chose (`STATE_KEYS`: the pane
 * layout, the window's size, first-run records and the like) is not a setting
 * and is not listed. Nothing here holds a secret: the plugin secret store and
 * the device and host keys are not settings.
 *
 * Built on first use rather than at load: `types.ts` re-exports this module and
 * this one reads `types.ts`'s constants, so a table built at load would read
 * them before they exist.
 */

/** The Settings pages a setting sits on, by the ids `SettingsSections` gives them. */
export type SettingSection =
  | 'appearance'
  | 'keyboard'
  | 'speech'
  | 'terminal'
  | 'browser'
  | 'sessions'
  | 'archive'
  | 'agents'
  | 'permissions'
  | 'programs'
  | 'workspace'
  | 'computers'
  | 'sharing'
  | 'updates'

export type SettingKey = keyof AppSettings

/** One value a choice offers, and what the page calls it. */
export interface SettingOption {
  value: string
  label: string
}

/** The values a setting takes. */
export type SettingValues =
  | { kind: 'boolean' }
  | { kind: 'choice'; options: readonly SettingOption[] }
  | { kind: 'integer'; min: number; max: number }
  /** A theme's id: lower-case letters, digits and dashes. */
  | { kind: 'theme' }
  /** Null for the theme's own, or `#rrggbb` in lower case. */
  | { kind: 'accent' }
  /** As an accent, or `grey`. */
  | { kind: 'message' }
  /** Null for the default fonts, or one family's name. */
  | { kind: 'font' }
  /** Null to have Floti find it, or a program's absolute path. */
  | { kind: 'program' }
  /** Each program's command by its id, an absolute path; a program left out is found by Floti. */
  | { kind: 'programs' }
  /** An agent backend's id, such as `claude-code` or `codex`; never the plain backend's. */
  | { kind: 'backend' }
  /** Empty for the public relays, or one relay's `https://` address. */
  | { kind: 'relay' }
  /** The `https://` address of the relay that hands messages to a phone's push service. */
  | { kind: 'pushRelay' }
  /** Null for the OS's standard key, or a key with its modifiers, as `panelKey.ts` writes it. */
  | { kind: 'key' }
  /** As a key, and an arrow too. Null for `standard`. */
  | { kind: 'sessionKey'; standard: string }
  /** As a key, and a modifier at the right alone, as `speechKey.ts` writes it. */
  | { kind: 'speechKey' }
  /** Null for the system's own, or a microphone's name. */
  | { kind: 'microphone' }
  /** A list of absolute paths, at most `most` of them, and each once where `unique` says so. */
  | { kind: 'folders'; most: number | null; unique: boolean }
  /** The `http(s)` addresses of model servers, each once. */
  | { kind: 'modelServers' }
  /** Words Speech dictation writes the user's way, each a `SpeechWord`. */
  | { kind: 'words' }
  /** `automatic`, `none` or the id of a graphics card on the host. */
  | { kind: 'card' }
  /** Null for automatic, or bytes. */
  | { kind: 'bytes'; min: number; max: number }
  /** Null for Floti's own, or one absolute path. */
  | { kind: 'folder' }
  /** Null for none chosen, or one absolute path. */
  | { kind: 'file' }

/** Where a setting is kept: once on this device, or once for each host. */
export type SettingScope = 'device' | 'host'

export interface SettingEntry {
  key: SettingKey
  /** What the page calls it. */
  label: string
  /** What it does, in a sentence or two: what a session reads, and the page's hint unless `hint` says otherwise. */
  description: string
  /** What the page writes under the label when that is not the description: nothing, a sentence, or a sentence for each value. */
  hint?: string | null | Readonly<Record<string, string>>
  section: SettingSection
  values: SettingValues
  scope: SettingScope
  /** Its value on `host`, out of the settings read with that host's own keys laid over. */
  read: (settings: AppSettings, host: string) => unknown
  /** The patch that gives it `value` on `host`, from `settings` as they stand. */
  patch: (settings: AppSettings, host: string, value: unknown) => Partial<AppSettings>
  /** Its default on `host`. */
  defaultOn: (host: string) => unknown
}

/**
 * Keys of `AppSettings` that are state rather than settings, each with why the
 * page does not show it. Every validated key is a setting or one of these.
 */
export const STATE_KEYS: Readonly<Partial<Record<SettingKey, string>>> = {
  windowBounds: 'the window’s size and place, remembered',
  paneLayout: 'the tabs an earlier build left',
  firstRunCompletedAt: 'when setup was finished',
  walkthrough: 'where the guided first run stands',
  railHidden: 'what a right-click took off the rail',
  browserProjectUrls: 'the last address each project’s browser was on',
  hosts: 'the hosts on other computers, added and removed in Settings > Computers & phones with their own dialog',
  profilesCopiedToHostAt: 'when profiles were copied into the host',
  pluginsCopiedToHostAt: 'when plugins were copied into the host',
  noticesSeen: 'the newest notice shown from each host',
  sessionViews: 'the view last chosen for each session',
  chatSideHidden: 'whether the side of a wide chat was hidden, with its own button'
}

const options = (values: readonly string[], label: (value: string) => string): SettingOption[] =>
  values.map((value) => ({ value, label: label(value) }))

const integer = (bounds: { min: number; max: number }): SettingValues => ({
  kind: 'integer',
  min: bounds.min,
  max: bounds.max
})

/** An entry kept as one value on the device or the host, the common case. */
function plain(
  entry: Omit<SettingEntry, 'read' | 'patch' | 'defaultOn' | 'scope'> & Partial<Pick<SettingEntry, 'scope' | 'patch'>>
): SettingEntry {
  const key = entry.key
  return {
    scope: 'device',
    patch: (_settings, _host, value) => ({ [key]: value }) as Partial<AppSettings>,
    ...entry,
    read: (settings) => settings[key],
    defaultOn: () => DEFAULT_SETTINGS[key]
  }
}

export const SESSION_VIEW_LABELS: Readonly<Record<SessionView, string>> = { terminal: 'Terminal', chat: 'Chat' }

/** What the page writes under Agent levels, for each number it takes. */
const agentDepthHints = (): Record<string, string> =>
  Object.fromEntries(
    Array.from({ length: AGENT_DEPTH.max - AGENT_DEPTH.min + 1 }, (_, at) => AGENT_DEPTH.min + at).map((levels) => [
      String(levels),
      levels === 1
        ? 'Only your session can start agents.'
        : levels === 2
          ? 'Your session starts a reviewer, who starts a tester.'
          : `Agents can pass work down ${String(levels)} levels from your session.`
    ])
  )

function build(): readonly SettingEntry[] {
  return [
    plain({
      key: 'backendPaths',
      label: 'Program locations',
      description:
        'The command Floti runs for each program, such as claude for Claude Code. Each is found on PATH unless you set one.',
      hint: null,
      section: 'programs',
      values: { kind: 'programs' },
      scope: 'host',
      // A save lays its programs over the ones chosen, so one left out goes as null.
      patch: (settings, _host, value) => {
        const unset = Object.fromEntries(Object.keys(settings.backendPaths).map((backend) => [backend, null]))
        return { backendPaths: { ...unset, ...(value as object) } } as unknown as Partial<AppSettings>
      }
    }),

    plain({
      key: 'panelKey',
      label: 'Panel key',
      description:
        'Press it, then another key: an arrow goes to a panel, and the rest are listed if you wait. Press it twice to send it to the program.',
      hint: 'Press it, then an arrow to switch panels.',
      section: 'keyboard',
      values: { kind: 'key' }
    }),
    plain({
      key: 'nextSessionKey',
      label: 'Next session or group',
      description: 'Goes to the next group or session in the order of the sidebar.',
      hint: null,
      section: 'keyboard',
      values: { kind: 'sessionKey', standard: DEFAULT_NEXT_SESSION_KEY }
    }),
    plain({
      key: 'previousSessionKey',
      label: 'Previous session or group',
      description: 'Goes to the group or session before this one in the order of the sidebar.',
      hint: null,
      section: 'keyboard',
      values: { kind: 'sessionKey', standard: DEFAULT_PREVIOUS_SESSION_KEY }
    }),

    plain({
      key: 'scanRoots',
      label: 'Project folders',
      description:
        'The folders Floti looks in for workspaces and projects. Removing a folder only stops Floti scanning it.',
      section: 'workspace',
      values: { kind: 'folders', most: null, unique: false },
      scope: 'host'
    }),
    plain({
      key: 'pinnedProjects',
      label: 'Pinned projects',
      description: 'Shown first in the sidebar. Pin one with the star on its row.',
      hint: null,
      section: 'workspace',
      values: { kind: 'folders', most: PINNED_PROJECTS_MAX, unique: true },
      scope: 'host'
    }),

    plain({
      key: 'theme',
      label: 'Theme',
      description: 'Which theme is on screen: the dark one, the light one, or whichever the system is in.',
      section: 'appearance',
      values: {
        kind: 'choice',
        options: [
          { value: 'system', label: 'Match system appearance' },
          { value: 'light', label: 'Light' },
          { value: 'dark', label: 'Dark' }
        ]
      }
    }),
    plain({
      key: 'themeDark',
      label: 'Dark theme',
      description: 'The theme shown when the dark one is: a built-in’s id, such as nocturne, or one of your own.',
      section: 'appearance',
      values: { kind: 'theme' }
    }),
    plain({
      key: 'themeLight',
      label: 'Light theme',
      description: 'The theme shown when the light one is: a built-in’s id, such as daylight, or one of your own.',
      section: 'appearance',
      values: { kind: 'theme' }
    }),
    plain({
      key: 'paneGap',
      label: 'Panel spacing',
      description: `Space between panels in pixels, ${String(PANE_GAP.min)} to ${String(PANE_GAP.max)}.`,
      hint: null,
      section: 'appearance',
      values: integer(PANE_GAP)
    }),
    plain({
      key: 'cornerRadius',
      label: 'Corner radius',
      description: 'How round corners are, in pixels. Buttons, fields and dialogs are rounder in proportion.',
      hint: null,
      section: 'appearance',
      values: integer(CORNER_RADIUS)
    }),
    plain({
      key: 'density',
      label: 'List and header spacing',
      description: 'Compact reduces the spacing in lists and headers. Text size stays the same.',
      hint: null,
      section: 'appearance',
      values: {
        kind: 'choice',
        options: [
          { value: 'comfortable', label: 'Comfortable' },
          { value: 'compact', label: 'Compact' }
        ]
      }
    }),
    plain({
      key: 'accentColor',
      label: 'Accent color',
      description: "The theme's own, or one of these, fitted to stay readable on it.",
      hint: null,
      section: 'appearance',
      values: { kind: 'accent' }
    }),
    plain({
      key: 'messageColor',
      label: 'Your chat messages',
      description: "What your own messages in a chat stand on: the theme's own, grey, or one of the accents.",
      hint: null,
      section: 'appearance',
      values: { kind: 'message' }
    }),

    plain({
      key: 'terminalFontFamily',
      label: 'Font',
      description:
        'Choose one font. If it lacks a character, Floti draws that character with a default font (Cascadia Mono, SF Mono, Menlo or Consolas).',
      hint: null,
      section: 'terminal',
      values: { kind: 'font' }
    }),
    plain({
      key: 'terminalFontSize',
      label: 'Font size',
      description: `Point size, ${String(TERMINAL_FONT_SIZE.min)} to ${String(TERMINAL_FONT_SIZE.max)}.`,
      hint: null,
      section: 'terminal',
      values: integer(TERMINAL_FONT_SIZE)
    }),
    plain({
      key: 'terminalTextSmoothing',
      label: 'Text smoothing',
      description:
        'How the edges of letters are smoothed in every terminal: in color, as Windows does, or in gray, as Windows Terminal does.',
      hint: null,
      section: 'terminal',
      values: {
        kind: 'choice',
        options: [
          { value: 'color', label: 'Color' },
          { value: 'gray', label: 'Gray' }
        ]
      }
    }),
    plain({
      key: 'terminalCursorStyle',
      label: 'Cursor shape',
      description: 'The shape of the cursor in every terminal.',
      hint: null,
      section: 'terminal',
      values: {
        kind: 'choice',
        options: [
          { value: 'block', label: 'Block' },
          { value: 'underline', label: 'Underline' },
          { value: 'bar', label: 'Bar' }
        ]
      }
    }),
    plain({
      key: 'terminalCursorBlink',
      label: 'Blink cursor',
      description: 'Whether the cursor blinks in every terminal.',
      hint: null,
      section: 'terminal',
      values: { kind: 'boolean' }
    }),
    plain({
      key: 'terminalScrollback',
      label: 'Lines kept per terminal',
      description: 'Lines kept in each terminal. Lowering this limit immediately discards older lines.',
      hint: 'Lowering this limit deletes older lines immediately.',
      section: 'terminal',
      values: integer(TERMINAL_SCROLLBACK)
    }),
    plain({
      key: 'terminalShell',
      label: 'Terminal shell',
      description: 'What a terminal runs. Sessions are unaffected.',
      hint: null,
      section: 'programs',
      values: { kind: 'program' },
      scope: 'host'
    }),

    plain({
      key: 'sessionMcp',
      label: 'Read and manage other sessions',
      description:
        'Sessions Floti hosts can list every session running here - its name, its directory, whether it is busy or waiting on you - and, for the ones Floti started, what they are holding: child processes and listening ports. They can read the conversation of any session, past ones too, and stop, rename and resume one, with a toast on your screen.',
      hint: {
        true: 'Includes past conversations and permission to send messages or stop sessions.',
        false: 'Sessions can’t name themselves or send alerts.'
      },
      section: 'permissions',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'defaultBackend',
      label: 'Default program',
      description:
        'New sessions use this program unless you choose another. Each host keeps its own. If a host does not have it installed, that host uses the first program it has.',
      hint: null,
      section: 'sessions',
      values: { kind: 'backend' },
      scope: 'host'
    }),
    plain({
      key: 'newSessionView',
      label: 'Open new sessions in',
      description:
        'The view a new session opens in: its terminal, or its conversation as a chat. Either can be switched to the other at any time.',
      hint: null,
      section: 'sessions',
      values: { kind: 'choice', options: options(SESSION_VIEWS, (view) => SESSION_VIEW_LABELS[view as SessionView]) }
    }),
    plain({
      key: 'notifyDefault',
      label: 'Notify me',
      description:
        'What your phone is told about each session. To choose something else for one session, use the menu in its header. A session that another session started does not notify you when it finishes unless you choose Every response for it.',
      hint: null,
      section: 'sessions',
      values: {
        kind: 'choice',
        options: options(NOTIFY_LEVELS, (level) => NOTIFY_LEVEL_LABELS[level as NotifyLevel])
      },
      scope: 'host'
    }),
    plain({
      key: 'notifyFromComputer',
      label: 'Notify my phone while I use a computer',
      description:
        'Off, your phone is notified only while it is where you last used Floti. A notification you asked an agent for is sent either way, unless the session’s notifications are off.',
      hint: 'Off keeps your phone quiet while you’re using Floti on a computer.',
      section: 'sessions',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'restoreWithoutAsking',
      label: 'After a crash',
      description: 'What the next start does with the sessions Floti was running when it stopped without shutting down. On, Resume all: it reopens every one, where it was. Off, Ask which to reopen: it lists them and asks.',
      hint: null,
      section: 'sessions',
      values: { kind: 'boolean' }
    }),
    {
      key: 'quitSessions',
      label: 'When I quit Floti',
      description:
        'What quitting Floti does to the sessions it started on a host: end them, after asking when any are running, or keep them running there. Kept on this device, for each host.',
      hint: 'Only sessions started from this device.',
      section: 'sessions',
      values: {
        kind: 'choice',
        options: [
          { value: 'keep', label: 'Keep running' },
          { value: 'end', label: 'End sessions' }
        ]
      },
      scope: 'host',
      read: (settings, host) => quitChoice(settings, host),
      patch: (settings, host, value) =>
        ({ quitSessions: { ...settings.quitSessions, [host]: value } }) as Partial<AppSettings>,
      defaultOn: (host) => quitChoice(DEFAULT_SETTINGS, host)
    },

    plain({
      key: 'sessionAgents',
      label: 'Let sessions start agents',
      description:
        'Every session you start gets the floti-agents tools and floti agent. A profile can turn it off for its own sessions.',
      hint: 'A profile can turn this off for its sessions.',
      section: 'agents',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'desktopMcp',
      label: 'Open views and change settings',
      description:
        "Every session you start gets the floti-desktop tools and floti desktop: asked to show you something, it opens a file, a project's page or Settings beside it, shows a folder in Files or offers History. The keyboard stays where it is, and a session you are not looking at changes nothing on show. It can read and change these settings, and add and remove plugins, with a toast you can undo.",
      hint: 'Sessions can also add or remove plugins and run diagnostics.',
      section: 'permissions',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'artifacts',
      label: 'Create and edit artifacts',
      description:
        'Every session you start gets the floti-artifacts tools and their skill: it can publish a page Floti keeps, and find, read and change the ones kept there.',
      hint: 'Sessions can read saved artifacts and publish pages.',
      section: 'permissions',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'agentChildrenPerParent',
      label: 'Agents per session',
      description: 'How many agents one session can run at once. A start past the limit is refused.',
      hint: null,
      section: 'agents',
      values: integer(AGENT_CHILDREN_PER_PARENT),
      scope: 'host'
    }),
    plain({
      key: 'agentCommandsPerParent',
      label: 'Commands per session',
      description:
        'How many commands one session can run at once with floti agent run. Commands and agents are counted separately. A run past the limit is refused.',
      hint: null,
      section: 'agents',
      values: integer(AGENT_COMMANDS_PER_PARENT),
      scope: 'host'
    }),
    plain({
      key: 'agentSessionsPerHost',
      label: 'Agents on this computer',
      description:
        'How many sessions started by agents can run on one host at once. Sessions you start yourself do not count toward these limits.',
      hint: null,
      section: 'agents',
      values: integer(AGENT_SESSIONS_PER_HOST),
      scope: 'host'
    }),
    plain({
      key: 'agentDepth',
      label: 'Agent levels',
      description:
        'How many levels of agents can start other agents. At 2, a session can start an agent, and that agent can start one more.',
      hint: agentDepthHints(),
      section: 'agents',
      values: integer(AGENT_DEPTH),
      scope: 'host'
    }),
    plain({
      key: 'agentStartsPerParent',
      label: 'Total agents started',
      description: 'How many sessions one session can start in total, including ones that have finished.',
      hint: 'Includes agents that have finished.',
      section: 'agents',
      values: integer(AGENT_STARTS_PER_PARENT),
      scope: 'host'
    }),

    plain({
      key: 'filesWrap',
      label: 'Wrap long lines',
      description: 'Notes always wrap while you edit them.',
      hint: null,
      section: 'browser',
      values: { kind: 'boolean' }
    }),

    plain({
      key: 'browserReach',
      label: 'Allowed sites',
      description:
        'Which sites the browser pane can open: all sites, or this machine only. With this machine only, anything that is not localhost, 127.0.0.1 or ::1 is refused and nothing is fetched.',
      hint: null,
      section: 'browser',
      values: {
        kind: 'choice',
        options: [
          { value: 'web', label: 'All sites' },
          { value: 'local', label: 'Localhost only' }
        ]
      }
    }),
    plain({
      key: 'browserSearch',
      label: 'Address bar search',
      description:
        'What the address bar does with something that is not an address: send it to a search engine when you press Enter, or say it is not an address. Nothing is sent while you type.',
      hint: null,
      section: 'browser',
      values: {
        kind: 'choice',
        options: options(BROWSER_SEARCH_ENGINES, (search) => browserSearchName(search as BrowserSearch) ?? 'Off')
      }
    }),
    plain({
      key: 'browserMcp',
      label: 'Control the browser',
      description:
        'Sessions can open and control their own pages. They can read and control one of your pages only after you share it from the browser bar.',
      hint: 'Sessions can use their own pages and any you share with them.',
      section: 'permissions',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'browserMcpLocalOnly',
      label: 'Limit sessions to localhost',
      description:
        'Limits the browser tools of sessions on any host to localhost, even when the browser pane can open more. Off, sessions can open the same sites as the browser pane. Kept on this device.',
      hint: 'Otherwise, sessions can open any site allowed above.',
      section: 'browser',
      values: { kind: 'boolean' }
    }),

    plain({
      key: 'reachAnywhere',
      label: 'Allow phone access from any network',
      description:
        'Your phone can reach this computer from any network while Floti runs on it. A relay passes the traffic on and cannot read it.',
      hint: null,
      section: 'computers',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'sharePages',
      label: 'Share web pages with your tailnet',
      description:
        'Web pages your sessions serve get a link that opens on your other devices. Anyone on your tailnet can open them. You and agents can also make public links, which anyone can open. This computer’s name becomes public in certificate records. Needs Tailscale.',
      hint: 'You and agents can create links anyone can open. Certificate records will show this computer’s name publicly.',
      section: 'sharing',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'speech',
      label: 'Basic dictation',
      description:
        'Writes down what you say, on this computer. Turning it on downloads the speech model once, about 690 MB. What you say stays on this computer and is never saved. Speech model: Parakeet by NVIDIA, CC BY 4.0.',
      section: 'speech',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'speechCleanup',
      label: 'Improved dictation',
      description:
        'A language model on this computer turns what was said into what was meant: “Send it at three, no, four” becomes “Send it at four”. Better quality. Takes slightly longer and uses slightly more resources. Turning it on downloads the model once. Used only while Basic dictation is on. English only. Language model: Gemma 4 by Google, Apache 2.0.',
      hint: 'Better quality. Takes slightly longer and uses slightly more resources.',
      section: 'speech',
      values: { kind: 'boolean' },
      scope: 'host'
    }),
    plain({
      key: 'speechKey',
      label: 'Key',
      description: 'Hold it to talk, or press it once to start and once to stop. It cannot be the panel key.',
      hint: 'Hold it to talk, or press it once to start and once to stop.',
      section: 'speech',
      values: { kind: 'speechKey' }
    }),
    plain({
      key: 'speechMicrophone',
      label: 'Microphone',
      description: 'The microphone Speech dictation listens with. While it is not there, the system’s own is used.',
      hint: null,
      section: 'speech',
      values: { kind: 'microphone' }
    }),
    plain({
      key: 'speechWords',
      label: 'Custom words',
      description: 'Names and words Speech dictation should spell your way. What a word sounds like is replaced by it. Its meaning is read by Improved dictation alone, to tell the word from an ordinary one that sounds the same.',
      section: 'speech',
      values: { kind: 'words' },
      scope: 'host'
    }),
    plain({
      key: 'localModelFolders',
      label: 'Model folders',
      description:
        'Folders on this computer to look for local models in. The folders of Hugging Face, LM Studio and llama.cpp are looked in without being added.',
      hint: null,
      section: 'programs',
      values: { kind: 'folders', most: LOCAL_MODEL_FOLDERS_MAX, unique: true },
      scope: 'host'
    }),
    plain({
      key: 'localModelCard',
      label: 'Graphics card',
      description: 'The graphics card local models run on.',
      hint: null,
      section: 'programs',
      values: { kind: 'card' },
      scope: 'host'
    }),
    plain({
      key: 'localModelMemoryLimit',
      label: 'Memory limit',
      description: 'The most of this computer’s memory local models may take. Automatic leaves a quarter for everything else.',
      hint: null,
      section: 'programs',
      values: { kind: 'bytes', ...LOCAL_MODEL_MEMORY },
      scope: 'host'
    }),
    plain({
      key: 'localModelProgramFolder',
      label: 'llama.cpp folder',
      description: 'The folder llama.cpp, which runs local models, is downloaded to.',
      hint: null,
      section: 'programs',
      values: { kind: 'folder' },
      scope: 'host'
    }),
    plain({
      key: 'localModelProgram',
      label: 'llama.cpp location',
      description:
        'A llama.cpp you already have, which runs local models in place of any other: llama-server, or a folder it is in. It is run once to check it.',
      hint: null,
      section: 'programs',
      values: { kind: 'program' },
      scope: 'host'
    }),
    plain({
      key: 'localModelServers',
      label: 'Servers',
      description:
        'Model servers whose models are used as local ones, such as an Ollama on another computer. Ollama, LM Studio and llama.cpp on this computer are found without being added. Nothing is started, loaded or set on a server, and one that wants a key can’t be used.',
      hint: null,
      section: 'programs',
      values: { kind: 'modelServers' },
      scope: 'host'
    }),
    plain({
      key: 'localModelPreset',
      label: 'Preset file',
      description:
        'A preset file you have for llama.cpp’s router (--models-preset). Its options are used for local models, unless you set one here, and models only it names are added. The file is never written. With none chosen, the one LLAMA_ARG_MODELS_PRESET names is used.',
      hint: null,
      section: 'programs',
      values: { kind: 'file' },
      scope: 'host'
    }),
    plain({
      key: 'reachRelay',
      label: 'Relay',
      description: 'The https:// address of a relay you run. Leave it empty to use the public ones.',
      hint: null,
      section: 'computers',
      values: { kind: 'relay' },
      scope: 'host'
    }),
    // On no page: a phone's notifications need no other than Floti's own.
    plain({
      key: 'pushRelay',
      label: 'Relay for phone notifications',
      description:
        'The https:// address of the relay that hands notifications to your phone’s push service. It cannot read them. Nothing is sent to it until a phone has notifications on.',
      section: 'computers',
      values: { kind: 'pushRelay' },
      scope: 'host'
    }),
    plain({
      key: 'reachSshPort',
      label: 'SSH port',
      description: 'The port of the SSH server on this computer. A phone reaches nothing else.',
      hint: 'Phones can reach only this port.',
      section: 'computers',
      values: integer(REACH_SSH_PORT),
      scope: 'host'
    }),

    plain({
      key: 'transcriptArchiveMaxBytes',
      label: 'Archive size limit',
      description: 'Floti removes the oldest archived conversations first. Lowering this limit can delete saved copies immediately.',
      hint: 'Lowering this limit can delete the oldest copies immediately.',
      section: 'archive',
      values: integer(TRANSCRIPT_ARCHIVE_BYTES),
      scope: 'host'
    }),

    plain({
      key: 'updateCheck',
      label: 'Install updates automatically',
      description:
        "This PC's host checks for a new version at most once a day and installs it without ending sessions. Check now works either way.",
      hint: 'Checks once a day.',
      section: 'updates',
      values: { kind: 'boolean' },
      scope: 'host'
    })
  ]
}

let table: readonly SettingEntry[] | null = null
let byKey: ReadonlyMap<SettingKey, SettingEntry> | null = null

/** Every setting the Settings page shows, in the page's order. */
export function settingsTable(): readonly SettingEntry[] {
  table ??= build()
  return table
}

/** The entry for `key`, which the page and the tools look up by. Throws for a key that is not a setting. */
export function settingEntry(key: SettingKey): SettingEntry {
  byKey ??= new Map(settingsTable().map((entry) => [entry.key, entry]))
  const entry = byKey.get(key)
  if (entry === undefined) throw new Error(`${key} is not a setting the Settings page shows`)
  return entry
}

/** The entry named `name`, or null when no setting has that name. */
export function findSettingEntry(name: string): SettingEntry | null {
  return settingsTable().find((entry) => entry.key === name) ?? null
}

/** What the page writes under a setting's label while it holds `value`: its hint, or nothing. */
export function settingHint(key: SettingKey, value?: unknown): string | undefined {
  const entry = settingEntry(key)
  if (entry.hint === null) return undefined
  if (entry.hint === undefined) return entry.description
  if (typeof entry.hint === 'string') return entry.hint
  return entry.hint[String(value)] ?? entry.description
}

/** Whether `value` can be the name of a microphone. */
export const isMicrophoneName = (value: unknown): value is string => typeof value === 'string' && value.trim() !== '' && value.length <= 300

/** Whether `value` can be the choice of a graphics card, as the host checks it. */
export const isLocalModelCard = (value: unknown): value is string => typeof value === 'string' && /^[a-z0-9-]{1,100}$/.test(value)

/** Whether `value` is a list of words Speech dictation can be given, as the host checks it. */
export function isSpeechWords(value: unknown): value is SpeechWord[] {
  const text = (part: unknown): boolean =>
    typeof part === 'string' && part.trim() !== '' && [...part].length <= SPEECH_WORDS.letters
  return (
    Array.isArray(value) &&
    value.length <= SPEECH_WORDS.most &&
    value.every((entry: unknown) => {
      if (typeof entry !== 'object' || entry === null) return false
      const { word, heard, what } = entry as Record<string, unknown>
      return (
        text(word) &&
        Array.isArray(heard) &&
        heard.length <= SPEECH_WORDS.heard &&
        heard.every(text) &&
        (what === null || text(what))
      )
    })
  )
}

/** A path absolute on Windows or on macOS and Linux: the host it is kept on may be either. */
const ABSOLUTE = /^(?:[a-zA-Z]:[\\/]|[\\/])/

/** Whether `value` is empty or a relay's address: one bare http or https URL, as the host checks it. */
export function isRelay(value: string): boolean {
  return value === '' || isBareUrl(value, ['https:', 'http:'])
}

/** Whether `value` is a list of model servers' addresses as the host checks it: each one bare http or https URL, and once. */
export function areModelServers(value: unknown): value is string[] {
  if (!Array.isArray(value) || value.length > LOCAL_MODEL_SERVERS_MAX) return false
  const known = new Set<string>()
  return value.every((address: unknown) => {
    if (typeof address !== 'string' || !isBareUrl(address, ['https:', 'http:'])) return false
    const plain = plainAddress(address)
    return !known.has(plain) && known.add(plain) !== undefined
  })
}

/** An address as two that name one server are the same. */
function plainAddress(address: string): string {
  if (!URL.canParse(address)) return address
  const { protocol, host, pathname } = new URL(address)
  // The port its scheme has anyway is not in `host`.
  return `${protocol}//${host}${pathname.replace(/\/+$/, '').replace(/\/v1$/, '').replace(/\/+$/, '')}`
}

/** Whether two addresses name one model server. */
export const isSameServer = (one: string, other: string): boolean => plainAddress(one) === plainAddress(other)

/** A model server's address as it is kept, of what was typed: `localhost:8000` is `http://localhost:8000`. */
export function modelServerAddress(typed: string): string {
  const address = typed.trim()
  return address.includes('://') ? address : `http://${address}`
}

/** Whether `value` is one bare https URL, as the host checks where it hands a phone's messages. */
export function isPushRelay(value: string): boolean {
  return isBareUrl(value, ['https:'])
}

/** Whether `value` is a URL of one of `protocols` that says where a server is and nothing more. */
function isBareUrl(value: string, protocols: readonly string[]): boolean {
  if (value !== value.trim() || !URL.canParse(value)) return false
  const url = new URL(value)
  const bare = url.username === '' && url.password === '' && url.search === '' && url.hash === ''
  return protocols.includes(url.protocol) && url.hostname !== '' && bare
}

const ACCENT_HEX = /^#[0-9a-f]{6}$/

/** Characters a font family may not hold: they would end the inline style it goes into. */
const FONT_PUNCTUATION = ";{}<>,\\/*\"'`"

/** The values `values` takes, as a phrase: "true or false", "one of web or local". */
export function describeSettingValues(values: SettingValues): string {
  switch (values.kind) {
    case 'boolean':
      return 'true or false'
    case 'choice':
      return `one of ${values.options.map((option) => option.value).join(', ')}`
    case 'integer':
      return `a whole number from ${String(values.min)} to ${String(values.max)}`
    case 'theme':
      return 'a theme’s id: lower-case letters, digits and dashes'
    case 'accent':
      return 'null for the theme’s own, or a colour as #rrggbb in lower case'
    case 'message':
      return `null for the theme’s own, ${GREY_MESSAGES}, or a colour as #rrggbb in lower case`
    case 'font':
      return 'null for the built-in stack, or one font family’s name'
    case 'program':
      return 'null to have Floti find it, or the program’s absolute path'
    case 'programs':
      return 'each program’s command by its id, such as claude-code, as an absolute path; a program left out is found by Floti'
    case 'backend':
      return 'a program’s id, such as claude-code or codex'
    case 'relay':
      return 'a relay’s https:// address, or empty for the public ones'
    case 'pushRelay':
      return 'a relay’s https:// address'
    case 'key':
      return `null for the standard key (${DEFAULT_PANEL_KEY}, on a Mac ${MAC_PANEL_KEY}), or Ctrl, Alt, Shift and Meta in that order and then the key by its place on a US keyboard, such as Ctrl+Shift+KeyB, or a function key; no arrow, and none terminals need, such as Ctrl+KeyC`
    case 'sessionKey':
      return `null for the standard key (${values.standard}), or Ctrl, Alt, Shift and Meta in that order and then the key by its place on a US keyboard, such as Ctrl+Shift+KeyB or Alt+ArrowDown, or a function key; none terminals need, such as Ctrl+KeyC`
    case 'speechKey':
      return `null for the standard key (${DEFAULT_SPEECH_KEY}, on a Mac ${MAC_SPEECH_KEY}), one of ControlRight, AltRight, ShiftRight and MetaRight, or a key that can be the panel key and is not it, such as F9 or Ctrl+Shift+KeyB`
    case 'microphone':
      return 'null for the system’s own, or a microphone’s name as the system gives it'
    case 'folders':
      return `a list of ${values.most === null ? '' : `at most ${String(values.most)} `}absolute folder paths${values.unique ? ', each once' : ''}`
    case 'modelServers':
      return `a list of at most ${String(LOCAL_MODEL_SERVERS_MAX)} http:// or https:// addresses, each once and without a user name, a password or a query`
    case 'words':
      return `a list of at most ${String(SPEECH_WORDS.most)} words, each as {"word": "Trackr", "heard": ["tracker"], "what": null}: the word, what it sounds like, which the word replaces, and its meaning or null, none over ${String(SPEECH_WORDS.letters)} letters`
    case 'card':
      return 'automatic, none for the processor alone, or the id of a graphics card on that computer'
    case 'bytes':
      return `null for automatic, or a whole number of bytes from ${String(values.min)} to ${String(values.max)}`
    case 'folder':
      return 'null for a folder of Floti’s own, or a folder’s absolute path'
    case 'file':
      return 'null for none, or a file’s absolute path'
  }
}

/** Why `value` is not one `values` takes, naming what it does take, or null when it is one. */
export function settingValueProblem(values: SettingValues, value: unknown): string | null {
  const fits = ((): boolean => {
    switch (values.kind) {
      case 'boolean':
        return typeof value === 'boolean'
      case 'choice':
        return typeof value === 'string' && values.options.some((option) => option.value === value)
      case 'integer':
        return (
          typeof value === 'number' && Number.isInteger(value) && value >= values.min && value <= values.max
        )
      case 'theme':
        return typeof value === 'string' && value.length <= THEME_ID_MAX_LENGTH && THEME_ID_PATTERN.test(value)
      case 'accent':
        return value === null || (typeof value === 'string' && ACCENT_HEX.test(value))
      case 'message':
        return value === null || value === GREY_MESSAGES || (typeof value === 'string' && ACCENT_HEX.test(value))
      case 'font':
        return (
          value === null ||
          (typeof value === 'string' &&
            value.trim() !== '' &&
            value.length <= 100 &&
            ![...value].some((ch) => ch.charCodeAt(0) < 0x20 || FONT_PUNCTUATION.includes(ch)))
        )
      case 'program':
        return value === null || (typeof value === 'string' && value.trim() !== '' && ABSOLUTE.test(value))
      case 'programs':
        return (
          typeof value === 'object' &&
          value !== null &&
          !Array.isArray(value) &&
          Object.entries(value as Record<string, unknown>).every(
            ([backend, path]) =>
              backend.trim() !== '' && typeof path === 'string' && path.trim() !== '' && ABSOLUTE.test(path)
          )
        )
      case 'backend':
        return typeof value === 'string' && BACKEND_ID_PATTERN.test(value) && value !== PLAIN_BACKEND
      case 'relay':
        return typeof value === 'string' && isRelay(value)
      case 'pushRelay':
        return typeof value === 'string' && isPushRelay(value)
      case 'key':
        return value === null || (typeof value === 'string' && isPanelKey(value))
      case 'sessionKey':
        return value === null || (typeof value === 'string' && isSessionKey(value))
      case 'speechKey':
        return value === null || (typeof value === 'string' && isSpeechKey(value))
      case 'microphone':
        return value === null || isMicrophoneName(value)
      case 'folders': {
        if (!Array.isArray(value)) return false
        if (values.most !== null && value.length > values.most) return false
        const seen = new Set<string>()
        for (const folder of value) {
          if (typeof folder !== 'string' || folder.trim() === '' || !ABSOLUTE.test(folder)) return false
          if (values.unique && seen.has(folder.toLowerCase())) return false
          seen.add(folder.toLowerCase())
        }
        return true
      }
      case 'modelServers':
        return areModelServers(value)
      case 'words':
        return isSpeechWords(value)
      case 'card':
        return isLocalModelCard(value)
      case 'bytes':
        return (
          value === null ||
          (typeof value === 'number' && Number.isInteger(value) && value >= values.min && value <= values.max)
        )
      case 'folder':
      case 'file':
        return value === null || (typeof value === 'string' && value.trim() !== '' && ABSOLUTE.test(value))
    }
  })()
  return fits ? null : `it takes ${describeSettingValues(values)}`
}

/** `value` as the page would say it: on or off, a choice's label, a number, a list. */
export function settingValueWords(values: SettingValues, value: unknown): string {
  if (values.kind === 'boolean') return value === true ? 'on' : 'off'
  if (values.kind === 'choice') {
    return values.options.find((option) => option.value === value)?.label ?? String(value)
  }
  if (values.kind === 'relay' && value === '') return 'the public relays'
  if (values.kind === 'backend' && typeof value === 'string') return backendName(value)
  if (value === null) {
    if (values.kind === 'accent' || values.kind === 'message') return 'the theme’s own'
    if (values.kind === 'font') return 'the default fonts'
    if (values.kind === 'program') return 'found by Floti'
    if (values.kind === 'key' || values.kind === 'sessionKey' || values.kind === 'speechKey') return 'the standard key'
    if (values.kind === 'microphone') return 'the system’s own'
    if (values.kind === 'bytes') return 'automatic'
    if (values.kind === 'folder') return 'Floti’s own'
    if (values.kind === 'file') return 'none'
  }
  if (values.kind === 'words' && isSpeechWords(value)) {
    return value.length === 0 ? 'none' : value.map((entry) => entry.word).join(', ')
  }
  if (Array.isArray(value)) return value.length === 0 ? 'none' : value.join(', ')
  if (values.kind === 'programs' && typeof value === 'object' && value !== null) {
    const chosen = Object.entries(value as Record<string, unknown>)
    return chosen.length === 0
      ? 'each found by Floti'
      : chosen.map(([backend, path]) => `${backend}: ${String(path)}`).join(', ')
  }
  return String(value)
}
