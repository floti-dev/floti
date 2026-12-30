import {
  DEFAULT_NEXT_SESSION_KEY,
  DEFAULT_PREVIOUS_SESSION_KEY,
  describeSettingValues,
  findSettingEntry,
  HOST_SETTING_KEYS,
  LOCAL_HOST_KEY,
  panelKeyIn,
  settingsTable,
  settingValueProblem,
  settingValueWords,
  speechKeyIn,
  STATE_KEYS,
  type AppSettings,
  type PluginInfo,
  type SettingEntry,
  type SettingKey,
  type SettingValues
} from '@floti/core/types'
import { isMac, SETTINGS_SECTIONS } from '@floti/ui'
import { HOST_WORKSPACE_KEYS } from '../../../shared/host/records'
import type { DesktopCall, DesktopToolResult } from './host/desktopTools'

/**
 * `desktop_settings` and `desktop_set`, as the window answers them: a
 * session reads Floti's settings and changes them, through the same save the
 * Settings page makes.
 *
 * What a setting is called, what it does and the values it takes are the
 * settings table's (`settingsTable` in core), which the page draws its labels
 * and hints from. Plugins' switches are not
 * app settings but each host's plugin state, so they are listed beside them
 * as `plugin.<id>.on` and `plugin.<id>.tools` and changed through the host's
 * own `plugins:setEnabled` and `plugins:setTools`. What a plugin's own page in
 * Settings sets is `plugin.<id>.settings.<key>`, but for its secrets, which are
 * in no list and are only the user's to type. `session.<number>.moreStarts`,
 * set to true, lets a session start more agents as Allow more under it does.
 *
 * A set is judged whole before anything is written: every name must be a
 * setting and every value one it takes. One refusal and nothing in the call
 * changes. What it does change shows the user a toast
 * naming the session, with Undo, which puts back every value the call
 * changed - also when a write fails partway, for whatever was already
 * written, and the answer then says what changed and what did not.
 *
 * A setting a host keeps (`HOST_WORKSPACE_KEYS`) is read from and written
 * to the host the call names, or the caller's own host when it names none:
 * the host whose connection delivered the call. Every window attached to
 * that host hears the change, and the host's sessions follow it. Every
 * answer names the host it read or changed, by its name and id.
 */

/** A host the window reaches, as the tools name it. */
export interface SettingsHost {
  id: string
  name: string
}

/** What the window does for the settings tools, given by the app. */
export interface DesktopSettingsWindow {
  /** This PC's host, then each host on another computer the window is connected to. */
  hosts(): readonly SettingsHost[]
  /** The settings as Settings shows them for `host`: this device's, with that host's own keys laid over. */
  settingsOn(host: string): Promise<AppSettings>
  /** `host`'s plugins, as Settings lists them. */
  pluginsOn(host: string): Promise<readonly PluginInfo[]>
  /** Saves `patch` as the Settings page does: the host's own keys on `host`, the rest on this device. */
  save(host: string, patch: Partial<AppSettings>): Promise<void>
  /**
   * Checks and keeps the program `path` for `backend` on `host`, as Locate in
   * Settings does. It rejects, saying why, for one the host will not run, and
   * nothing is kept.
   */
  locateProgram(host: string, backend: string, path: string): Promise<void>
  /** Turns a plugin (`on`) or its tools (`tools`) on or off on `host`, as Settings does. */
  setPlugin(host: string, path: string, which: PluginSwitch, on: boolean): Promise<void>
  /** Sets a value on a plugin's page in Settings, or with null goes back to its default. */
  setPluginSetting(host: string, plugin: string, key: string, value: PluginSettingValue): Promise<void>
  /** The sessions of `host` that a limit on their starts holds now. */
  heldStarts(host: string): readonly number[]
  /** Lets a session start more agents, as Allow more does. */
  allowMore(host: string, session: number): Promise<void>
  /** What the window calls session `session` of `host`. */
  sessionName(host: string, session: number): string
  /**
   * Shows the toast saying what changed, with its Undo: null once Undo put it
   * back, else why not, or with no button for what has none. The next toast
   * `about` the same settings takes its place.
   */
  raise(title: string, detail: string | null, undo: (() => Promise<string | null>) | null, about: string): void
}

export type PluginSwitch = 'on' | 'tools'

const PLUGIN_NAME = /^plugin\.(.+)\.(on|tools)$/
const PLUGIN_SETTING = /^plugin\.(.+?)\.settings\.(.+)$/
const MORE_STARTS = /^session\.([1-9]\d{0,14})\.moreStarts$/

const BOOLEAN: SettingValues = { kind: 'boolean' }

const sectionLabel = (section: string): string =>
  SETTINGS_SECTIONS.find((each) => each.id === section)?.label ?? section

const answered = (sentence: string, structured: unknown): DesktopToolResult => ({
  content: [
    { type: 'text', text: sentence },
    { type: 'text', text: JSON.stringify(structured) }
  ]
})

const refused = (sentence: string): DesktopToolResult => ({ content: [{ type: 'text', text: sentence }], isError: true })

const readable = (error: unknown): string => (error instanceof Error ? error.message : String(error))

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b)

/** A host as an answer names it: its name, then its id. */
const named = (host: SettingsHost): string => `${host.name} (${host.id})`

/** One plugin switch on one host. */
interface PluginSwitchOn {
  plugin: PluginInfo & { id: string }
  which: PluginSwitch
  value: boolean
}

/** The switches `plugins` give, by name. A plugin with no id Floti could read has none a session can name. */
function pluginSwitches(plugins: readonly PluginInfo[]): Map<string, PluginSwitchOn> {
  const switches = new Map<string, PluginSwitchOn>()
  for (const plugin of plugins) {
    if (plugin.id === null) continue
    const named = plugin as PluginInfo & { id: string }
    switches.set(`plugin.${plugin.id}.on`, { plugin: named, which: 'on', value: plugin.enabled })
    if (plugin.agent !== null) {
      switches.set(`plugin.${plugin.id}.tools`, { plugin: named, which: 'tools', value: plugin.agent.enabled })
    }
  }
  return switches
}

type PluginSettingSpec = PluginInfo['settings'][number]
export type PluginSettingValue = PluginInfo['settingValues'][string]

/** One value of a plugin's own settings on one host. */
interface PluginSettingOn {
  plugin: PluginInfo & { id: string }
  spec: Exclude<PluginSettingSpec, { type: 'secret' }>
  value: PluginSettingValue
}

/** What `plugins` have on their pages in Settings, by name, without the secrets. */
function pluginSettings(plugins: readonly PluginInfo[]): Map<string, PluginSettingOn> {
  const settings = new Map<string, PluginSettingOn>()
  for (const plugin of plugins) {
    if (plugin.id === null) continue
    const named = plugin as PluginInfo & { id: string }
    for (const spec of plugin.settings) {
      if (spec.type === 'secret') continue
      settings.set(`plugin.${plugin.id}.settings.${spec.key}`, { plugin: named, spec, value: plugin.settingValues[spec.key] ?? null })
    }
  }
  return settings
}

const pluginSettingLabel = ({ plugin, spec }: PluginSettingOn): string => `${plugin.name}: ${spec.label}`

const pluginDefault = ({ spec }: PluginSettingOn): PluginSettingValue => spec.default ?? null

/** The values one takes, in words. */
function pluginValues({ spec }: PluginSettingOn): string {
  switch (spec.type) {
    case 'text':
      return 'text'
    case 'toggle':
      return 'true or false'
    case 'select':
      return spec.options.map(({ value }) => JSON.stringify(value)).join(', ')
    case 'number': {
      const from = spec.min === undefined ? '' : ` from ${String(spec.min)}`
      const to = spec.max === undefined ? '' : ` up to ${String(spec.max)}`
      return `a number${from}${to}`
    }
  }
}

/** Whether one takes `value`; null goes back to its default. The host judges it again. */
function takesValue({ spec }: PluginSettingOn, value: unknown): value is PluginSettingValue {
  if (value === null) return true
  switch (spec.type) {
    case 'text':
      return typeof value === 'string'
    case 'toggle':
      return typeof value === 'boolean'
    case 'select':
      return spec.options.some((option) => option.value === value)
    case 'number':
      return typeof value === 'number' && Number.isFinite(value) && value >= (spec.min ?? -Infinity) && value <= (spec.max ?? Infinity)
  }
}

const pluginLabel = (each: PluginSwitchOn): string =>
  each.which === 'on' ? `${each.plugin.name} is on` : `${each.plugin.name}’s tools`

const pluginDescription = (each: PluginSwitchOn): string =>
  each.which === 'on'
    ? `Whether the ${each.plugin.name} plugin runs on the host: its pages, panels, background and tools.`
    : `Whether new sessions are offered the ${each.plugin.name} plugin’s tools, as ${each.plugin.agent?.server ?? 'its own server'}.`

/** What a host's read gave: its settings and plugins, or why it could not be read. */
interface HostRead {
  host: SettingsHost
  settings: AppSettings | null
  plugins: readonly PluginInfo[] | null
  problem: string | null
}

async function readHost(window: DesktopSettingsWindow, host: SettingsHost): Promise<HostRead> {
  const [settings, plugins] = await Promise.allSettled([window.settingsOn(host.id), window.pluginsOn(host.id)])
  const problems = [settings, plugins].flatMap((each) => (each.status === 'rejected' ? [readable(each.reason)] : []))
  return {
    host,
    settings: settings.status === 'fulfilled' ? settings.value : null,
    plugins: plugins.status === 'fulfilled' ? plugins.value : null,
    problem: problems.length === 0 ? null : problems.join('; ')
  }
}

/** One line of the listing, as the JSON gives it. */
interface Listed {
  name: string
  label: string
  section: string
  description: string
  values: string
  default: unknown
  scope: 'device' | 'host'
  /** For a setting kept on this device. */
  value?: unknown
  /** For one kept per host: each host's value, where it could be read. */
  byHost?: Record<string, unknown>
}

function listedEntry(entry: SettingEntry, reads: readonly HostRead[]): Listed {
  const base = {
    name: entry.key,
    label: entry.label,
    section: entry.section,
    description: entry.description,
    values: describeSettingValues(entry.values),
    scope: entry.scope
  }
  if (entry.scope === 'device') {
    const local = reads[0]?.settings ?? null
    return { ...base, default: entry.defaultOn(LOCAL_HOST_KEY), value: local === null ? null : entry.read(local, LOCAL_HOST_KEY) }
  }
  const byHost: Record<string, unknown> = {}
  const defaults: Record<string, unknown> = {}
  for (const read of reads) {
    defaults[read.host.id] = entry.defaultOn(read.host.id)
    if (read.settings !== null) byHost[read.host.id] = entry.read(read.settings, read.host.id)
  }
  const one = new Set(Object.values(defaults).map((each) => JSON.stringify(each))).size <= 1
  return { ...base, default: one ? entry.defaultOn(LOCAL_HOST_KEY) : defaults, byHost }
}

function listedPlugins(reads: readonly HostRead[]): Listed[] {
  const byName = new Map<string, Listed>()
  for (const read of reads) {
    for (const [name, each] of pluginSwitches(read.plugins ?? [])) {
      const listed = byName.get(name) ?? {
        name,
        label: pluginLabel(each),
        section: 'plugins',
        description: pluginDescription(each),
        values: describeSettingValues(BOOLEAN),
        default: true,
        scope: 'host' as const,
        byHost: {}
      }
      listed.byHost = { ...listed.byHost, [read.host.id]: each.value }
      byName.set(name, listed)
    }
    for (const [name, each] of pluginSettings(read.plugins ?? [])) {
      const listed = byName.get(name) ?? {
        name,
        label: pluginSettingLabel(each),
        section: 'plugins',
        description: each.spec.description ?? '',
        values: `${pluginValues(each)}, or null for its default`,
        default: pluginDefault(each),
        scope: 'host' as const,
        byHost: {}
      }
      listed.byHost = { ...listed.byHost, [read.host.id]: each.value }
      byName.set(name, listed)
    }
  }
  return [...byName.values()]
}

/** Allow more, for each session a limit on its starts holds. */
const listedStarts = (window: DesktopSettingsWindow, reads: readonly HostRead[]): Listed[] =>
  reads.flatMap(({ host }) =>
    window.heldStarts(host.id).map((session) => ({
      name: `session.${String(session)}.moreStarts`,
      label: startsLabel(window, host.id, session),
      section: 'agents',
      description: 'It has made as many starts as it may. True allows it more.',
      values: 'true',
      default: false,
      scope: 'host' as const,
      byHost: { [host.id]: false }
    }))
  )

const startsLabel = (window: DesktopSettingsWindow, host: string, session: number): string =>
  `More agent starts for ${window.sessionName(host, session)}`

function listingLine(listed: Listed): string {
  const value =
    listed.scope === 'device'
      ? `= ${JSON.stringify(listed.value)}`
      : Object.entries(listed.byHost ?? {})
          .map(([host, value]) => `${host}: ${JSON.stringify(value)}`)
          .join(' · ') || '(no host could be read)'
  return [
    `${listed.name} ${value}`,
    `  ${listed.label} (${sectionLabel(listed.section)}${listed.scope === 'host' ? ', kept per host' : ''}). ${listed.description}`,
    `  Takes ${listed.values}. Default ${JSON.stringify(listed.default)}.`
  ].join('\n')
}

/** Answers `desktop_settings`: every setting, its value and what it takes, and each host's plugins' switches. */
export async function listSettings(call: DesktopCall, window: DesktopSettingsWindow): Promise<DesktopToolResult> {
  const reads = await Promise.all(window.hosts().map((host) => readHost(window, host)))
  const local = reads.find((read) => read.host.id === LOCAL_HOST_KEY)
  if (local === undefined || local.settings === null) {
    const where = local === undefined ? `this PC’s host (${LOCAL_HOST_KEY})` : named(local.host)
    return refused(`Floti’s window could not read its settings on ${where}: ${local?.problem ?? 'it is not there'}.`)
  }
  const settings = [...settingsTable().map((entry) => listedEntry(entry, reads)), ...listedPlugins(reads), ...listedStarts(window, reads)]
  const hosts = reads.map((read) => ({
    id: read.host.id,
    name: read.host.name,
    yours: read.host.id === call.host,
    ...(read.problem === null ? {} : { unreadable: read.problem })
  }))
  const hostWords = hosts
    .map((host) => `${host.id} (${host.name}${host.yours ? ', your session’s' : ''}${host.unreadable === undefined ? '' : `, could not be read: ${host.unreadable}`})`)
    .join(', ')
  const sentence = [
    `Floti’s ${String(settings.length)} settings: each one’s name and value, what it is and does, the values it takes and its default. Change one with desktop_set, by name. One kept per host changes on your own session’s host unless you name another. Hosts: ${hostWords}.`,
    '',
    ...settings.map(listingLine)
  ].join('\n')
  return answered(sentence, { hosts, settings })
}

/** One change a set makes, judged and ready to write. */
type Change =
  | { kind: 'setting'; entry: SettingEntry; from: unknown; to: unknown }
  | { kind: 'plugin'; name: string; each: PluginSwitchOn; to: boolean }
  | { kind: 'pluginSetting'; name: string; each: PluginSettingOn; from: PluginSettingValue; to: PluginSettingValue }
  | { kind: 'starts'; name: string; label: string; session: number; to: true }

function changeLabel(change: Change): string {
  if (change.kind === 'setting') return change.entry.label
  if (change.kind === 'starts') return change.label
  return change.kind === 'plugin' ? pluginLabel(change.each) : pluginSettingLabel(change.each)
}

const changeName = (change: Change): string => (change.kind === 'setting' ? change.entry.key : change.name)

function changeWords(change: Change): string {
  if (change.kind === 'setting') return settingValueWords(change.entry.values, change.to)
  if (change.kind === 'starts') return 'allowed'
  if (change.kind === 'plugin' || typeof change.to === 'boolean') return change.to ? 'on' : 'off'
  return change.to === null || change.to === '' ? 'its default' : String(change.to)
}

/** What it was before. */
const changeFrom = (change: Change): unknown =>
  change.kind === 'plugin' ? change.each.value : change.kind === 'starts' ? false : change.from

/** Whether `value` reads as an object of names to values. */
const isChanges = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value) && Object.keys(value).length > 0

/** The change `name` asks for, judged against `settings` and `switches` as they are, or why it is refused. */
function judge(
  name: string,
  to: unknown,
  settings: AppSettings,
  plugins: readonly PluginInfo[],
  host: SettingsHost,
  window: DesktopSettingsWindow
): Change | string {
  const starts = MORE_STARTS.exec(name)
  if (starts !== null) {
    const session = Number(starts[1])
    const label = startsLabel(window, host.id, session)
    return to === true ? { kind: 'starts', name, label, session, to } : `${name} (${label}) takes true; ${JSON.stringify(to)} is not it.`
  }
  if (PLUGIN_SETTING.test(name)) {
    const settings = pluginSettings(plugins)
    const each = settings.get(name)
    if (each === undefined) return `${name} is not a plugin’s setting on ${host.name} that a session may set: desktop_settings lists them.`
    if (!takesValue(each, to)) return `${name} (${pluginSettingLabel(each)}) takes ${pluginValues(each)}; ${JSON.stringify(to)} is not one.`
    return { kind: 'pluginSetting', name, each, from: same(each.value, pluginDefault(each)) ? null : each.value, to: same(to, pluginDefault(each)) ? null : to }
  }
  const switches = pluginSwitches(plugins)
  const plugin = PLUGIN_NAME.exec(name)
  if (plugin !== null) {
    const each = switches.get(name)
    if (each === undefined) {
      const named = [...switches.keys()]
      return `${name} is not a plugin switch on ${host.name}${named.length === 0 ? ', which has no plugins' : `: it has ${named.join(', ')}`}.`
    }
    if (typeof to !== 'boolean') return `${name} (${pluginLabel(each)}) takes true or false; ${JSON.stringify(to)} is not one.`
    return { kind: 'plugin', name, each, to }
  }
  const entry = findSettingEntry(name)
  if (entry === null) {
    const state = Object.hasOwn(STATE_KEYS, name) ? STATE_KEYS[name as SettingKey] : undefined
    return state === undefined
      ? `${name} is not one of Floti’s settings: desktop_settings lists them by name.`
      : `${name} is not a setting but something Floti remembers (${state}), so a session does not change it.`
  }
  const problem = settingValueProblem(entry.values, to)
  if (problem !== null) return `${name} (${entry.label}) takes ${describeSettingValues(entry.values)}; ${JSON.stringify(to)} is not one.`
  const other = keyInTheWay(entry, to, settings)
  if (other !== null) return `${name} (${entry.label}) cannot be ${String(to ?? 'the standard key')}: it is ${other.key} (${other.label}).`
  return { kind: 'setting', entry, from: entry.read(settings, host.id), to }
}

/** What each of Floti's keys is on this computer, by its setting. */
const KEYS_IN_USE = {
  panelKey: (value: string | null) => panelKeyIn(value, isMac()),
  nextSessionKey: (value: string | null) => value ?? DEFAULT_NEXT_SESSION_KEY,
  previousSessionKey: (value: string | null) => value ?? DEFAULT_PREVIOUS_SESSION_KEY,
  speechKey: (value: string | null) => speechKeyIn(value, isMac())
} as const
type KeyInUse = keyof typeof KEYS_IN_USE

/** The setting that has the key already, where the key to talk would be another of Floti's keys, or another that one. */
function keyInTheWay(entry: SettingEntry, to: unknown, settings: AppSettings): SettingEntry | null {
  if (!Object.hasOwn(KEYS_IN_USE, entry.key)) return null
  const key = entry.key as KeyInUse
  const wanted = KEYS_IN_USE[key](to as string | null)
  const others = (Object.keys(KEYS_IN_USE) as KeyInUse[]).filter((each) => each !== key && (key === 'speechKey' || each === 'speechKey'))
  const taken = others.find((each) => KEYS_IN_USE[each](settings[each]) === wanted)
  return taken === undefined ? null : findSettingEntry(taken)
}

const hostKept = (key: string): boolean => (HOST_WORKSPACE_KEYS as readonly string[]).includes(key)

/** Where `change` lands: this device, or `host` for what a host keeps and for its plugins. */
function landing(change: Change, host: SettingsHost): string {
  if (change.kind !== 'setting' || hostKept(change.entry.key)) return `on ${host.name}`
  return change.entry.scope === 'host' ? `on this device, for ${host.name}` : 'on this device'
}

/** Whether `change` is to a setting that governs what a host's sessions run and may do. */
const governsSessions = (change: Change): boolean =>
  change.kind === 'setting' && (HOST_SETTING_KEYS as readonly string[]).includes(change.entry.key)

/** What a write did: the changes it made, and the ones it could not, with why. */
interface Written {
  done: Change[]
  failed: { changes: Change[]; problem: string } | null
  /** Changes after the failure, which were not tried. */
  untried: Change[]
}

type SettingChange = Extract<Change, { kind: 'setting' }>

const namesPrograms = (change: SettingChange): boolean => change.entry.values.kind === 'programs'

/** Has the host check and keep each program `change` names anew, then lets go of those it leaves out. All of it, or none. */
async function writePrograms(window: DesktopSettingsWindow, host: string, change: SettingChange, settings: AppSettings): Promise<void> {
  const from = change.from as Readonly<Record<string, string>>
  const to = change.to as Readonly<Record<string, string>>
  const located: Record<string, string> = {}
  try {
    for (const [backend, path] of Object.entries(to)) {
      if (from[backend] === path) continue
      await window.locateProgram(host, backend, path)
      located[backend] = path
    }
  } catch (error) {
    const now = { ...settings, backendPaths: { ...from, ...located } }
    if (Object.keys(located).length > 0) await window.save(host, change.entry.patch(now, host, from))
    throw error
  }
  if (Object.keys(from).some((backend) => !(backend in to))) await window.save(host, change.entry.patch(settings, host, to))
}

/**
 * Writes `changes` on `host` as Settings writes them, in steps that land
 * whole or not at all: this device's settings in one save, the host's own in
 * another, then each of the rest. It stops at the first step that fails. The
 * programs an agent names are checked by the host first; an Undo (`isUndo`)
 * puts back what was there.
 */
async function write(
  window: DesktopSettingsWindow,
  host: string,
  changes: readonly Change[],
  settings: AppSettings,
  isUndo = false
): Promise<Written> {
  const settingChanges = changes.filter((change): change is SettingChange => change.kind === 'setting')
  const steps: Change[][] = [
    settingChanges.filter((change) => !hostKept(change.entry.key)),
    settingChanges.filter((change) => hostKept(change.entry.key) && (isUndo || !namesPrograms(change))),
    ...settingChanges.filter((change) => !isUndo && namesPrograms(change)).map((change) => [change]),
    ...changes.filter((change) => change.kind !== 'setting').map((change) => [change])
  ].filter((step) => step.length > 0)
  const done: Change[] = []
  let current = settings
  for (const [index, step] of steps.entries()) {
    try {
      const first = step[0]
      if (first?.kind === 'plugin') {
        await window.setPlugin(host, first.each.plugin.path, first.each.which, first.to)
      } else if (first?.kind === 'pluginSetting') {
        await window.setPluginSetting(host, first.each.plugin.id, first.each.spec.key, first.to)
      } else if (first?.kind === 'starts') {
        await window.allowMore(host, first.session)
      } else if (!isUndo && first?.kind === 'setting' && namesPrograms(first)) {
        await writePrograms(window, host, first, current)
      } else {
        let patch: Partial<AppSettings> = {}
        for (const change of step) {
          if (change.kind === 'setting') patch = { ...patch, ...change.entry.patch({ ...current, ...patch }, host, change.to) }
        }
        await window.save(host, patch)
        current = { ...current, ...patch }
      }
      done.push(...step)
    } catch (error) {
      return { done, failed: { changes: step, problem: readable(error) }, untried: steps.slice(index + 1).flat() }
    }
  }
  return { done, failed: null, untried: [] }
}

/** The same changes, back to what each was. Starts that were allowed stay. */
const reversed = (changes: readonly Change[]): Change[] =>
  changes.flatMap((change) => {
    if (change.kind === 'starts') return []
    return change.kind === 'plugin' ? { ...change, to: change.each.value } : ({ ...change, from: change.to, to: change.from } as Change)
  })

/**
 * Answers `desktop_set`: judges every change and refuses the call whole for
 * any refusal, writes the rest, and raises the toast with Undo for whatever
 * was written, saying what landed where and what failed.
 */
export async function setSettings(call: DesktopCall, window: DesktopSettingsWindow): Promise<DesktopToolResult> {
  const args = (typeof call.arguments === 'object' && call.arguments !== null ? call.arguments : {}) as Record<string, unknown>
  const hosts = window.hosts()
  const hostId = typeof args.host === 'string' ? args.host : call.host
  const host = hosts.find((each) => each.id === hostId)
  if (host === undefined) {
    return refused(
      `${hostId} is not a host this window is connected to: ${hosts.map((each) => `${each.id} (${each.name})`).join(', ')}. Nothing was changed.`
    )
  }
  if (!isChanges(args.changes)) {
    return refused(
      `Say what to change in changes: each setting’s name and its new value, such as {"sessionAgents": false}. Nothing was changed on ${named(host)}.`
    )
  }
  const names = Object.keys(args.changes)
  const needsPlugins = names.some((name) => name.startsWith('plugin.'))
  let settings: AppSettings
  let plugins: readonly PluginInfo[]
  try {
    settings = await window.settingsOn(host.id)
    plugins = needsPlugins ? await window.pluginsOn(host.id) : []
  } catch (error) {
    return refused(`Floti’s window could not read the settings on ${named(host)}: ${readable(error)}. Nothing was changed.`)
  }

  const judged = names.map((name) => judge(name, (args.changes as Record<string, unknown>)[name], settings, plugins, host, window))
  const refusals = judged.filter((each): each is string => typeof each === 'string')
  if (refusals.length > 0) return refused(`${refusals.join(' ')} Nothing was changed on ${named(host)}.`)
  const changes = (judged as Change[]).filter((change) => !same(changeFrom(change), change.to))
  if (changes.length === 0) {
    return answered(
      `Nothing to change on ${named(host)}: ${names.join(', ')} ${names.length === 1 ? 'is' : 'are'} already as asked.`,
      { changed: [], host: host.id, hostName: host.name }
    )
  }

  const { done, failed, untried } = await write(window, host.id, changes, settings)
  const listed = (some: readonly Change[]): string =>
    some.map((change) => `${changeLabel(change)}: ${changeWords(change)} (${changeName(change)})`).join('; ')
  if (done.length === 0) {
    return refused(
      `Floti could not save ${listed(failed?.changes ?? [])} on ${named(host)}: ${failed?.problem ?? 'it did not say why'}.${untried.length === 0 ? '' : ` ${listed(untried)} was not tried.`} Nothing was changed.`
    )
  }

  const who = window.sessionName(call.host, call.session)
  const undo = async (): Promise<string | null> => {
    let now: AppSettings
    try {
      now = await window.settingsOn(host.id)
    } catch (error) {
      return readable(error)
    }
    const back = await write(window, host.id, reversed(done), now, true)
    return back.failed === null ? null : back.failed.problem
  }
  const undoes = reversed(done).length > 0
  window.raise(
    done.length === 1 ? `${who} changed a setting` : `${who} changed ${String(done.length)} settings`,
    done.map((change) => `${changeLabel(change)}: ${changeWords(change)}`).join(' · '),
    undoes ? undo : null,
    JSON.stringify([host.id, ...done.map(changeName).sort()])
  )

  const changed = done.map((change) => `${changeLabel(change)}: ${changeWords(change)} (${changeName(change)}) ${landing(change, host)}`)
  const follows = done.some(governsSessions)
    ? ` ${host.name} follows at once: sessions it starts from now on get what it says.`
    : ''
  const toast = `The user sees a toast naming your session${undoes ? ', with Undo' : ''}`
  if (failed !== null) {
    return refused(
      `Changed for ${named(host)}: ${changed.join('; ')}, but Floti could not save ${listed(failed.changes)}: ${failed.problem}.${untried.length === 0 ? '' : ` ${listed(untried)} was not tried.`} ${toast}, for what changed.${follows}`
    )
  }
  return answered(`Changed for ${named(host)}: ${changed.join('; ')}. ${toast}.${follows}`, {
    changed: done.map((change) => ({
      name: changeName(change),
      from: changeFrom(change),
      to: change.to,
      landed: landing(change, host)
    })),
    host: host.id,
    hostName: host.name
  })
}
