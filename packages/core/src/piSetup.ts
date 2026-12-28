/**
 * Pi's own configuration as a host answers it on `piSetup:*` (protocol 4.41):
 * the shapes of `channels/pi_setup.rs`, which says what each part means.
 */

export interface PiFile {
  readonly path: string
  /** Why Pi ignores it; null where it does not. */
  readonly problem: { readonly line: number | null; readonly message: string } | null
}

export interface PiSwitch {
  readonly id: string
  readonly on: boolean
}

/** A server's key, as far as anybody is told it. */
export type PiKey =
  | { readonly kind: 'none' }
  | { readonly kind: 'variable'; readonly name: string }
  | { readonly kind: 'command' }
  | { readonly kind: 'set' }

export interface PiServerModel {
  readonly id: string
  readonly contextWindow: number | null
  readonly maxTokens: number | null
  readonly reasoning: boolean
}

export interface PiServer {
  readonly id: string
  readonly name: string
  readonly baseUrl: string
  readonly api: string
  readonly key: PiKey
  readonly developerRole: boolean
  readonly reasoningEffort: boolean
  readonly models: readonly PiServerModel[]
}

export interface PiPreset {
  readonly id: string
  readonly name: string
  readonly baseUrl: string
  readonly api: string
  readonly developerRole: boolean
  readonly reasoningEffort: boolean
}

export interface PiSetup {
  readonly modelsFile: PiFile
  readonly settingsFile: PiFile
  readonly servers: readonly PiServer[]
  readonly presets: readonly PiPreset[]
  readonly favorites: readonly string[]
  readonly tools: readonly PiSwitch[]
  readonly extensions: readonly PiSwitch[]
  readonly packages: readonly string[]
}

export interface PiProvider {
  readonly id: string
  readonly name: string
  /** Null where Pi could not say. */
  readonly signedIn: boolean | null
  readonly common: boolean
}

/** A server to add (`id` null) or change. */
export interface PiServerDraft {
  id: string | null
  name: string
  baseUrl: string
  api: string
  /** `$NAME`, `!command`, or empty for none; null keeps the one it has. */
  key: string | null
  developerRole: boolean
  reasoningEffort: boolean
  models: PiServerModel[]
}

export type PiProbeRequest = Pick<PiServerDraft, 'id' | 'baseUrl' | 'api' | 'key'>

export interface PiProbed {
  readonly baseUrl: string
  readonly models: readonly PiServerModel[]
}

export interface PiSettingsPatch {
  favorites?: string[]
  tools?: PiSwitch[]
  extensions?: PiSwitch[]
}

export type PiRun =
  | { command: 'signIn'; provider: string }
  | { command: 'install'; source: string }
  | { command: 'remove'; source: string }
  | { command: 'updatePackages' }
  | { command: 'refreshModels' }

/** The ways a server is spoken to that a form offers, as Pi names them. */
export const PI_APIS: readonly { readonly id: string; readonly name: string }[] = [
  { id: 'openai-completions', name: 'OpenAI chat completions' },
  { id: 'openai-responses', name: 'OpenAI responses' },
  { id: 'anthropic-messages', name: 'Anthropic messages' }
]

const EXTENSION_NAMES: Readonly<Record<string, string>> = {
  mcp: 'MCP',
  codemode: 'Code mode',
  'tool-search': 'Tool search'
}

/** What a built-in extension of Pi's is called. */
export function piExtensionName(id: string): string {
  return EXTENSION_NAMES[id] ?? id
}
