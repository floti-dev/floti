import { act, renderHook } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import {
  BUILTIN_THEMES,
  DEFAULT_SETTINGS,
  type AppSettings,
  type ThemeDefinition,
  type ThemeListing,
  type ThemeState
} from '@floti/core/types'
import { settingsPatchOver } from '../../../shared/host/records'
import type { AgentSetup, AppInfo } from '../../../shared/ipc'
import { bridge } from './bridge.testkit'
import { useLauncher } from './useLauncher'
import { useSetup } from './useSetup'
import { useThemes } from './useThemes'
import { PATIENCE } from '../../../../../../test/patience'

vi.mock('./bridge', () => import('./bridge.testkit'))
// The terminal registries live outside React and are not what these tests are
// about; loading them would bring xterm into a document that cannot draw it.
vi.mock('./termprefs', () => ({ applyTerminalSettings: () => undefined }))

/**
 * The renderer's half of the settings surface: what reaches `<html>` and the
 * panes when the main process answers or pushes, and what the renderer asks
 * main for. The main half is `main/settings-ipc.test.ts`.
 */

beforeEach(() => {
  bridge.reset()
  // These hooks ask main for more than any one test is about. What a test does
  // not answer stays pending, so the hook waits quietly instead of throwing
  // into an unhandled rejection.
  bridge.whenUnanswered('pending')
})

const theme = (id: string): ThemeDefinition => {
  const found = BUILTIN_THEMES.find((t) => t.id === id)
  if (!found) throw new Error(`no built-in theme ${id}`)
  return found
}

const stateOf = (t: ThemeDefinition): ThemeState => ({
  preference: t.kind,
  resolved: t.kind,
  applied: { id: t.id, name: t.name, kind: t.kind, tokens: t.tokens, shadow: '', fallback: false }
})

/** A promise the test settles, for a request that has to stay in flight. */
function deferred<T>(): { promise: Promise<T>; resolve: (value: T) => void } {
  let resolve: (value: T) => void = () => undefined
  const promise = new Promise<T>((settle) => {
    resolve = settle
  })
  return { promise, resolve }
}

describe('useThemes', () => {
  it('paints the theme main reports, and every theme it pushes afterwards', async () => {
    bridge.answer('theme:current', () => stateOf(theme('graphite')))
    bridge.answer('themes:list', () => ({ dir: 'C:\\themes', themes: [...BUILTIN_THEMES], errors: [] }))
    const { result } = renderHook(() => useThemes())

    await vi.waitFor(() => expect(result.current.state?.applied.id).toBe('graphite'), { timeout: PATIENCE })
    const root = document.documentElement
    expect(root.dataset['theme']).toBe('graphite')
    expect(root.classList.contains('dark')).toBe(true)

    act(() => bridge.emit('theme:changed', stateOf(theme('daylight'))))
    expect(result.current.state?.applied.id).toBe('daylight')
    expect(root.dataset['theme']).toBe('daylight')
    expect(root.classList.contains('dark')).toBe(false)
    expect(root.style.colorScheme).toBe('light')
  })

  it('takes a new listing when the themes folder changes, with no restart', async () => {
    bridge.answer('themes:list', () => ({ dir: 'C:\\themes', themes: [...BUILTIN_THEMES], errors: [] }))
    const { result } = renderHook(() => useThemes())
    await vi.waitFor(() => expect(result.current.listing?.themes).toHaveLength(BUILTIN_THEMES.length), { timeout: PATIENCE })

    const ink: ThemeDefinition = { ...theme('nocturne'), id: 'ink', name: 'Ink', builtin: false, file: 'ink.json' }
    const next: ThemeListing = {
      dir: 'C:\\themes',
      themes: [...BUILTIN_THEMES, ink],
      errors: [{ file: 'broken.json', message: 'not JSON' }]
    }
    act(() => bridge.emit('themes:changed', next))
    expect(result.current.listing?.themes.map((t) => t.id)).toContain('ink')
    expect(result.current.listing?.errors).toEqual([{ file: 'broken.json', message: 'not JSON' }])
  })

  it('duplicates a theme in main, then shows the copy in the file manager', async () => {
    bridge.answer('themes:duplicate', ({ id }) => ({ file: `C:\\themes\\${id}-copy.json` }))
    bridge.answer('shell:showItem', () => undefined)
    const { result } = renderHook(() => useThemes())

    act(() => result.current.duplicate('graphite'))
    expect(bridge.invoked('themes:duplicate')).toEqual([{ id: 'graphite' }])
    await vi.waitFor(() => expect(bridge.invoked('shell:showItem')).toEqual([{ path: 'C:\\themes\\graphite-copy.json' }]), { timeout: PATIENCE })
  })
})

describe('useLauncher', () => {
  const settings = (over: Partial<AppSettings> = {}): AppSettings => ({ ...DEFAULT_SETTINGS, ...over })
  const APP_INFO: AppInfo = {
    version: '1.2.0',
    mode: 'portable',
    dataDir: 'C:\\floti-data',
    dbFile: 'C:\\floti-data\\desktop.db',
    migrations: [],
    versions: { electron: '43', chrome: '150', node: '24' },
    hostLogFile: null,
    windowsBuild: null,
    home: 'C:\\Users\\someone',
    releasesUrl: 'https://github.com/example/floti/releases/latest'
  }

  it('puts the shape settings on <html> whenever main says the settings changed', () => {
    const { result } = renderHook(() => useLauncher())
    act(() => bridge.emit('settings:changed', settings({ density: 'compact', paneGap: 9, cornerRadius: 5 })))

    expect(result.current.settings?.density).toBe('compact')
    const root = document.documentElement
    expect(root.dataset['density']).toBe('compact')
    expect(root.style.getPropertyValue('--floti-gap')).toBe('9px')
    expect(root.style.getPropertyValue('--floti-radius')).toBe('5px')
  })

  it('takes the settings as soon as they are read, without waiting on the app info', async () => {
    // app:info stays unanswered: it waits on the host's reading of the CLI, which the scan roots do not need.
    bridge.answer('settings:read', () => settings({ scanRoots: ['C:\\one'] }))
    const { result } = renderHook(() => useLauncher())
    await vi.waitFor(() => expect(result.current.settings?.scanRoots).toEqual(['C:\\one']), { timeout: PATIENCE })
    expect(result.current.info).toBeNull()
  })

  it('adds and removes scan roots through main, and rescans after each', async () => {
    bridge.answer('app:info', () => APP_INFO)
    bridge.answer('settings:read', () => settings({ scanRoots: ['C:\\one'] }))
    bridge.answer('roots:add', () => ['C:\\one', 'C:\\my repos'])
    bridge.answer('roots:remove', () => ['C:\\my repos'])
    const { result } = renderHook(() => useLauncher())
    await vi.waitFor(() => expect(result.current.settings?.scanRoots).toEqual(['C:\\one']), { timeout: PATIENCE })

    act(() => result.current.addRoot())
    await vi.waitFor(() => expect(result.current.settings?.scanRoots).toEqual(['C:\\one', 'C:\\my repos']), { timeout: PATIENCE })
    expect(bridge.invoked('discovery:scan')).toHaveLength(1)

    act(() => result.current.removeRoot('C:\\one'))
    expect(bridge.invoked('roots:remove')).toEqual([{ path: 'C:\\one' }])
    await vi.waitFor(() => expect(result.current.settings?.scanRoots).toEqual(['C:\\my repos']), { timeout: PATIENCE })
    expect(bridge.invoked('discovery:scan')).toHaveLength(2)
  })

  it('clears one agent’s picked program through settings:write naming only that agent, and adopts main’s answer', async () => {
    bridge.answer('settings:read', () => settings({ backendPaths: { 'claude-code': 'D:\\picked\\claude.cmd' } }))
    // The host's map gained pi's program after this window read it: the write
    // names only Claude Code, so main's answer keeps pi's.
    const held = { 'claude-code': 'D:\\picked\\claude.cmd', pi: 'D:\\pi.exe' }
    bridge.answer('settings:write', (patch) => settings(settingsPatchOver(patch, held)))
    const { result } = renderHook(() => useLauncher())
    await vi.waitFor(() => expect(result.current.settings).not.toBeNull(), { timeout: PATIENCE })

    act(() => result.current.clearAgentPath('claude-code'))
    expect(bridge.invoked('settings:write')).toEqual([{ backendPaths: { 'claude-code': null } }])
    await vi.waitFor(() => expect(result.current.settings?.backendPaths).toEqual({ pi: 'D:\\pi.exe' }), { timeout: PATIENCE })
  })
})

describe('useSetup', () => {
  const status = (over: Partial<AgentSetup>): AgentSetup => ({
    id: 'claude-code',
    name: 'Claude Code',
    installed: true,
    path: 'C:\\bin\\claude.cmd',
    source: 'discovered',
    version: '2.1.999 (Claude Code)',
    semver: '2.1.999',
    tested: true,
    testedRange: { min: '2.1.0', max: '2.2.0' },
    configDir: 'C:\\home\\.claude',
    configDirExists: true,
    auth: 'authenticated',
    authSignal: '.claude.json records a completed sign-in',
    error: null,
    ...over
  })

  it('reads the agents again whenever a chosen program changes, however it changed, and not for another setting', async () => {
    let answer = [status({ source: 'setting', path: 'D:\\picked\\claude.cmd' })]
    bridge.answer('setup:status', () => answer)
    const picked: AppSettings = { ...DEFAULT_SETTINGS, backendPaths: { 'claude-code': 'D:\\picked\\claude.cmd' } }
    const { result, rerender } = renderHook(({ settings }) => useSetup(settings, () => undefined), {
      initialProps: { settings: picked }
    })
    await vi.waitFor(() => expect(result.current.agents?.[0]?.source).toBe('setting'), { timeout: PATIENCE })

    // A new settings object with the same programs reads nothing again.
    rerender({ settings: { ...picked, backendPaths: { ...picked.backendPaths }, updateCheck: false } })
    answer = [status({ source: 'discovered' })]
    rerender({ settings: { ...picked, backendPaths: {} } })
    await vi.waitFor(() => expect(result.current.agents?.[0]?.source).toBe('discovered'), { timeout: PATIENCE })
    expect(result.current.agents?.[0]?.path).toBe('C:\\bin\\claude.cmd')
    expect(bridge.invoked('setup:status')).toHaveLength(2)
  })

  it('locates an agent’s program through the picker and shows what the host verified', async () => {
    const located = deferred<AgentSetup>()
    bridge.answer('setup:locateBackend', () => located.promise)
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, () => undefined))

    act(() => result.current.locateAgent('claude-code'))
    expect(bridge.invoked('setup:locateBackend')).toEqual([{ backend: 'claude-code' }])
    expect(result.current.checking).toBe(true)
    await act(async () => located.resolve(status({ source: 'setting', path: 'D:\\picked\\claude.cmd', version: '2.1.500' })))
    expect(result.current.checking).toBe(false)
    expect(result.current.agents?.[0]).toMatchObject({ source: 'setting', path: 'D:\\picked\\claude.cmd', version: '2.1.500' })
  })

  it('says the host could not be reached when the CLI status or its templates cannot be read, never none', async () => {
    const unreachable = 'No local host answered on its socket.'
    const refuse = (): never => {
      throw new Error(unreachable)
    }
    bridge.answer('setup:status', refuse)
    bridge.answer('template:list', refuse)
    const { result } = renderHook(() => useSetup(DEFAULT_SETTINGS, () => undefined))

    await vi.waitFor(() => expect(result.current.statusError).toBe(unreachable), { timeout: PATIENCE })
    // Could not look: no agents at all, not "not found" ones.
    expect(result.current.agents).toBeNull()

    act(() => result.current.openDialog('new'))
    await vi.waitFor(() => expect(result.current.templateProblems).toEqual([unreachable]), { timeout: PATIENCE })
  })
})

describe('useLauncher when the projects cannot be read', () => {
  it('says why in the sidebar rather than painting no projects', async () => {
    bridge.answer('app:info', () => ({}) as AppInfo)
    bridge.answer('settings:read', () => DEFAULT_SETTINGS)
    bridge.answer('discovery:cached', () => {
      throw new Error('No local host answered on its socket.')
    })
    const { result } = renderHook(() => useLauncher())
    await vi.waitFor(() => expect(result.current.scanError).toBe('No local host answered on its socket.'), {
      timeout: PATIENCE
    })
    expect(result.current.discovery).toBeNull()
  })
})
