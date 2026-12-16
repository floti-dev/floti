import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdtemp } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, inject, it } from 'vitest'
import { PATIENCE } from '../../../test/patience'
import { RUN_ROOT } from '../../../test/run-root'
import { hostEnvironment, startLocalHost, type HostPlaces } from '../src/main/host/launcher'
import type { HostSettings } from '../src/main/host/protocol'
import { forgetDriveAgents, reachDevHost } from '../scripts/drive-agents'
import { FLOTI_PLACES, REPO, endStartedProcesses, flotiAvailable, startFlotiHost, stopFlotiHost } from './floti-host'

/**
 * A dev host still running from a `--drive` window keeps the program each
 * agent launches in memory, and changes it only when its own settings are
 * written. A plain `pnpm dev` after it reaches that host the way its window
 * would and takes the fakes out through the host's settings write, which the
 * host announces on `settings:changed` from the same change listener that
 * points each backend at its program. Runs where `floti` has been built.
 */

afterEach(endStartedProcesses)

describe.runIf(flotiAvailable)('a dev host still running from a driven window', () => {
  it(
    "is told through its own settings write to launch the real agents' programs again",
    { timeout: PATIENCE * 4 },
    async () => {
      const root = await mkdtemp(join(inject(RUN_ROOT), 'drive host '))
      const base = join(root, 'Floti Dev')
      const dataDir = join(base, 'dev', 'floti-data')
      const places: HostPlaces = { ...FLOTI_PLACES, dataDir, templatesDir: join(dataDir, 'templates') }
      const deps = { platform: process.platform, env: process.env, tmpdir, exists: existsSync }
      const env = hostEnvironment(places, deps)
      const host = await startFlotiHost(env)

      // The window's own connection, as the --drive run's carry left the host.
      const fakes = {
        'claude-code': join(base, 'dev', 'fake-agents', 'bin', 'claude.cmd'),
        codex: join(base, 'dev', 'fake-agents', 'bin', 'codex.cmd')
      }
      const real = join(root, 'agents', 'other-agent.exe')
      const window = await startLocalHost(
        places,
        {
          ...deps,
          spawn: (command, args, options) => spawn(command, args, options),
          appVersion: '0.0.0',
          log: () => undefined,
          setTimeout: (run, ms) => setTimeout(run, ms),
          clearTimeout: (timer) => clearTimeout(timer as NodeJS.Timeout)
        },
        { startHost: false }
      )
      await window.connection.request('settings:write', { backendPaths: { ...fakes, 'other-agent': real } })
      let subscribed!: () => void
      const listening = new Promise<void>((settle) => (subscribed = settle))
      const changed = new Promise<HostSettings>((settle) => {
        window.connection.subscribe('settings:changed', {
          snapshot: () => subscribed(),
          event: (settings) => {
            if (settings.backendPaths['claude-code'] === undefined) settle(settings)
          }
        })
      })
      await listening

      const forgotten = await forgetDriveAgents(dataDir, base, {
        reach: reachDevHost({ dataDir, repoRoot: REPO, appVersion: '0.0.0', env: process.env })
      })

      expect(forgotten).toEqual({ dropped: ['claude-code', 'codex'], through: 'host' })
      expect((await changed).backendPaths).toEqual({ 'other-agent': real })
      expect((await window.connection.request('settings:read', null)).backendPaths).toEqual({ 'other-agent': real })

      await window.close()
      await stopFlotiHost(host, env)
    }
  )

  it('is not there to tell when none runs, and its database is written instead', { timeout: PATIENCE }, async () => {
    const root = await mkdtemp(join(inject(RUN_ROOT), 'drive no host '))
    const base = join(root, 'Floti Dev')
    const dataDir = join(base, 'dev', 'floti-data')

    const forgotten = await forgetDriveAgents(dataDir, base, {
      reach: reachDevHost({ dataDir, repoRoot: REPO, appVersion: '0.0.0', env: process.env })
    })

    expect(forgotten).toEqual({ dropped: [], through: 'database' })
  })
})
