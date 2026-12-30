import type { HostCheck, InstallOffer, InstallOutcome } from '@floti/core/types'
import { act, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { SettingsPaneProps } from './data'
import type { HostInstallActions, SettingsHost } from './HostInstall'
import { renderSettings } from './settings.testkit'

const NOT_FOUND_OFFER: InstallOffer = {
  system: { os: 'linux', cpu: 'x64', label: 'Linux x86_64' },
  found: null,
  action: 'install',
  how: 'install',
  sessions: null,
  talks: false
}

function actions(check: HostCheck, outcome: InstallOutcome = { ok: true, floti: '/home/me/.local/bin/floti', startsAtNextSignIn: false }) {
  return {
    check: vi.fn<HostInstallActions['check']>(async () => check),
    install: vi.fn<HostInstallActions['install']>(async () => outcome),
    cancel: vi.fn<HostInstallActions['cancel']>(async () => undefined)
  }
}

const show = (hostInstall: HostInstallActions, overrides: Partial<SettingsPaneProps> = {}) =>
  renderSettings({ section: 'computers', hostInstall, ...overrides })
const box = (): HTMLElement => screen.getByRole('listitem', { name: 'build-box' })

const host = (connection: SettingsHost['connection'], floti?: string): SettingsHost => ({
  host: { id: 'h-build', name: 'build-box', transport: { kind: 'ssh', target: 'me@build-box' }, ...(floti ? { floti } : {}) },
  connection
})

describe('installing floti from a host’s row in Settings > Computers & phones', () => {
  it('S13, S14: an update names the version found and the sessions it ends, on the button that does it', async () => {
    const install = actions({
      kind: 'offer',
      id: 'offer-2',
      offer: { ...NOT_FOUND_OFFER, action: 'update', found: { version: '2.1.0', protocol: '0.9' }, sessions: 2 }
    })
    const { props } = show(install, { hosts: [host({ state: 'tooOld', host: '0.9', client: '1.0' }, '/home/me/.local/bin/floti')] })
    const row = box()
    expect(row.querySelector('[data-settings-host-too-old]')?.textContent).toContain('Update host on build-box to connect.')
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    expect(install.check).toHaveBeenCalledWith({ host: 'h-build' })
    const panel = (await screen.findByText('Update host on build-box?')).closest('[data-settings-host-offer]') as HTMLElement
    expect(panel.querySelector('[data-settings-host-offer-found]')?.textContent).toContain('2.1.0')
    expect(panel.textContent).toContain('Stops the host and ends 2 sessions')
    expect(panel.textContent).toContain('Runs the floti.dev install command on build-box.')
    await userEvent.click(within(panel).getByRole('button', { name: 'Update host and end 2 sessions on build-box' }))
    await vi.waitFor(() => expect(props.onHostInstalled).toHaveBeenCalledWith('h-build', '/home/me/.local/bin/floti', { os: 'Linux', cpu: 'x86_64' }))
  })

  it('shows each line the install says while it runs, then its last line with the fix when it fails', async () => {
    const listeners = new Map<string, (line: string) => void>()
    let finish: (outcome: InstallOutcome) => void = () => undefined
    const install = {
      ...actions({ kind: 'offer', id: 'offer-4', offer: NOT_FOUND_OFFER }),
      install: vi.fn<HostInstallActions['install']>(
        () =>
          new Promise<InstallOutcome>((resolve) => {
            finish = resolve
          })
      ),
      progress: vi.fn<NonNullable<HostInstallActions['progress']>>((id, listener) => {
        listeners.set(id, listener)
        return () => listeners.delete(id)
      })
    }
    show(install, { hosts: [host({ state: 'missing', lastLine: 'sh: 1: floti: not found' })] })
    const row = box()
    await userEvent.click(within(row).getByRole('button', { name: 'Install host' }))
    await userEvent.click(await within(row).findByRole('button', { name: 'Install on build-box' }))
    expect(row.querySelector('[data-settings-host-working-first]')?.textContent).toBe('Installing on build-box…')
    act(() => listeners.get('offer-4')?.('Installing floti 2.6.0 for linux x64.'))
    expect(row.querySelector('[data-settings-host-working-line]')?.textContent).toBe('Installing floti 2.6.0 for linux x64.')
    act(() => finish({ ok: false, step: 'install', lastLine: 'curl: (6) Could not resolve host: floti.dev' }))
    const problem = await screen.findByRole('alert')
    expect(problem.querySelector('[data-settings-host-problem-line]')?.textContent).toBe(
      'curl: (6) Could not resolve host: floti.dev'
    )
    expect(problem.textContent).toContain('Run the install command from floti.dev on build-box to see why.')
  })

  it('S18: the sidebar’s Update floti starts the same update in the host’s row', async () => {
    const install = actions({ kind: 'offer', id: 'offer-3', offer: { ...NOT_FOUND_OFFER, action: 'update', found: { version: '2.1.0', protocol: '0.9' } } })
    const { rerender } = show(install, { hosts: [host({ state: 'tooOld', host: '0.9', client: '1.0' })] })
    expect(install.check).not.toHaveBeenCalled()
    rerender({ hosts: [host({ state: 'tooOld', host: '0.9', client: '1.0' })], hostUpdateRequest: { id: 'h-build', nonce: 1 } })
    // An install, which ends the sessions there, says first what it does.
    expect(await screen.findByText('Update host on build-box?')).toBeTruthy()
    expect(install.check).toHaveBeenCalledWith({ host: 'h-build' })
  })
})

describe('updating an older floti from a connected host’s row in Settings > Computers & phones', () => {
  const OLDER_OFFER: InstallOffer = {
    ...NOT_FOUND_OFFER,
    action: 'update',
    how: 'flotiUpdate',
    found: { version: '2.5.0', protocol: '3.1' },
    sessions: 0,
    talks: true
  }

  /** Install actions whose install never ends, to see the update running. */
  function neverEnding(offer: InstallOffer) {
    return {
      check: vi.fn<HostInstallActions['check']>(async () => ({ kind: 'offer', id: 'offer-3', offer })),
      install: vi.fn<HostInstallActions['install']>(() => new Promise<InstallOutcome>(() => undefined)),
      cancel: vi.fn<HostInstallActions['cancel']>()
    }
  }

  it('names both versions on a connected host whose floti is older, and Update floti runs floti update at once', async () => {
    const install = actions({ kind: 'offer', id: 'offer-3', offer: OLDER_OFFER }, { ok: true, startsAtNextSignIn: false })
    const { props } = show(install, {
      hosts: [host({ state: 'connected', version: '2.5.0', olderThan: '2.6.0' })]
    })
    const row = box()
    expect(within(row).getByText('Update available')).toBeTruthy()
    expect(row.querySelector('[data-settings-host-older]')?.textContent).toBe('Installed 2.5.0 Available 2.6.0')
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    expect(install.check).toHaveBeenCalledWith({ host: 'h-build' })
    // No question first: the update starts as the check answers.
    await vi.waitFor(() => expect(install.install).toHaveBeenCalledWith('offer-3', 'h-build'))
    expect(screen.queryByText('Update host on build-box?')).toBeNull()
    expect(row.querySelector('[data-settings-host-offer]')).toBeNull()
    // floti update replaced floti where it was: no new path to keep.
    await vi.waitFor(() => expect(row.querySelector('[data-settings-host-working]')).toBeNull())
    expect(props.onHostInstalled).not.toHaveBeenCalled()
  })

  it('the sidebar’s Update floti runs floti update at once too', async () => {
    const install = neverEnding(OLDER_OFFER)
    const hosts = [host({ state: 'connected', version: '2.5.0', olderThan: '2.6.0' })]
    const { rerender } = show(install, { hosts })
    rerender({ hosts, hostUpdateRequest: { id: 'h-build', nonce: 1 } })
    expect(await screen.findByText('Updating the host on build-box from 2.5.0…')).toBeTruthy()
    expect(install.install).toHaveBeenCalledWith('offer-3', 'h-build')
    expect(screen.queryByText('Update host on build-box?')).toBeNull()
  })

  it('an older floti’s sentence comes back once a failed update is put away', async () => {
    show(
      actions({ kind: 'offer', id: 'offer-3', offer: OLDER_OFFER }, { ok: false, step: 'update', lastLine: 'no network' }),
      { hosts: [host({ state: 'connected', version: '2.5.0', olderThan: '2.6.0' })] }
    )
    const row = box()
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    await userEvent.click(await within(row).findByRole('button', { name: 'Back' }))
    expect(row.querySelector('[data-settings-host-older]')?.textContent).toContain('Installed 2.5.0')
  })

  it('a floti update over the login that went well records no path, so the link tries to connect at once', async () => {
    const install = actions(
      { kind: 'offer', id: 'offer-6', offer: { ...OLDER_OFFER, talks: false } },
      { ok: true, startsAtNextSignIn: false }
    )
    const { props } = show(install, {
      hosts: [host({ state: 'tooOld', host: '3.1', client: '3.2' })]
    })
    const row = box()
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    await vi.waitFor(() => expect(props.onReconnectHost).toHaveBeenCalledWith('h-build'))
    expect(install.install).toHaveBeenCalledWith('offer-6', 'h-build')
    expect(props.onHostInstalled).not.toHaveBeenCalled()
  })

  it('a floti update that failed there shows its last line with the fix', async () => {
    const install = actions(
      { kind: 'offer', id: 'offer-5', offer: OLDER_OFFER },
      { ok: false, step: 'update', lastLine: 'floti-2.6.0-linux-x64 does not match its signature.' }
    )
    show(install, { hosts: [host({ state: 'connected', version: '2.5.0', olderThan: '2.6.0' })] })
    const row = box()
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    const problem = await screen.findByRole('alert')
    expect(problem.textContent).toContain('The host update failed on build-box')
    expect(problem.querySelector('[data-settings-host-problem-line]')?.textContent).toBe(
      'floti-2.6.0-linux-x64 does not match its signature.'
    )
  })

  it('a connected host on this Floti’s floti, or one that names no version, offers nothing', () => {
    show(actions({ kind: 'ready', found: { version: '2.6.0', protocol: '3.1' }, system: NOT_FOUND_OFFER.system }), {
      hosts: [host({ state: 'connected', version: '2.6.0' })]
    })
    const row = box()
    expect(within(row).queryByRole('button', { name: 'Update host' })).toBeNull()
    expect(row.querySelector('[data-settings-host-older]')).toBeNull()
    expect(within(row).getByText('Connected')).toBeTruthy()
  })
})

describe('a floti update running from a host’s row, and how it ends', () => {
  const UPDATE_OFFER: InstallOffer = {
    ...NOT_FOUND_OFFER,
    action: 'update',
    how: 'flotiUpdate',
    found: { version: '2.5.0', protocol: '3.1' },
    sessions: null,
    talks: true
  }

  /** Install actions whose install ends only when the test says, and whose progress the test tells. */
  function running(offer: InstallOffer) {
    let finish: (outcome: InstallOutcome) => void = () => undefined
    const listeners = new Map<string, (line: string) => void>()
    const install = {
      check: vi.fn<HostInstallActions['check']>(async () => ({ kind: 'offer', id: 'offer-7', offer })),
      install: vi.fn<HostInstallActions['install']>(
        () =>
          new Promise<InstallOutcome>((resolve) => {
            finish = resolve
          })
      ),
      cancel: vi.fn<HostInstallActions['cancel']>(),
      progress: vi.fn<NonNullable<HostInstallActions['progress']>>((id, listener) => {
        listeners.set(id, listener)
        return () => listeners.delete(id)
      })
    }
    return { install, finish: (outcome: InstallOutcome) => finish(outcome), say: (id: string, line: string) => listeners.get(id)?.(line) }
  }

  async function startUpdate(offer: InstallOffer) {
    const r = running(offer)
    show(r.install, { hosts: [host({ state: 'connected', version: '2.5.0', olderThan: '2.6.0' })] })
    const row = box()
    await userEvent.click(within(row).getByRole('button', { name: 'Update host' }))
    const working = (await within(row).findByText(/^Updating the host on build-box/)).closest('[data-settings-host-working]') as HTMLElement
    return { ...r, row, working }
  }

  it('its first line names the floti it replaces, and nothing asks first', async () => {
    const { working, install } = await startUpdate(UPDATE_OFFER)
    expect(working.querySelector('[data-settings-host-working-first]')?.textContent).toBe('Updating the host on build-box from 2.5.0…')
    expect(install.install).toHaveBeenCalledWith('offer-7', 'h-build')
    expect(screen.queryByText('Update host on build-box?')).toBeNull()
  })

  it('shows each line the update says while it runs, and Stop waiting stops waiting for it', async () => {
    const r = await startUpdate(UPDATE_OFFER)
    expect(r.install.progress).toHaveBeenCalledWith('offer-7', expect.any(Function))
    act(() => r.say('offer-7', 'Downloading floti-2.6.0-linux-x64.'))
    const line = r.row.querySelector('[data-settings-host-working-line]')
    expect(line?.textContent).toBe('Downloading floti-2.6.0-linux-x64.')
    await userEvent.click(within(r.row).getByRole('button', { name: 'Stop waiting' }))
    expect(r.install.cancel).toHaveBeenCalledWith('offer-7')
    act(() => r.finish({ ok: null, ended: 'stoppedWaiting', lastLine: 'Downloading floti-2.6.0-linux-x64.' }))
    const notice = await screen.findByRole('status')
    expect(notice.textContent).toContain('Stopped waiting for build-box')
    expect(notice.textContent).toContain('It may still be running there.')
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('an update that found nothing newer is no failure', async () => {
    const r = await startUpdate(UPDATE_OFFER)
    act(() => r.finish({ ok: null, ended: 'upToDate', lastLine: 'floti 2.5.0 is up to date on stable (its newest is 2.5.0).' }))
    const notice = await screen.findByRole('status')
    expect(notice.textContent).toContain('Host on build-box is up to date')
    expect(notice.querySelector('[data-settings-host-notice-line]')?.textContent).toBe(
      'floti 2.5.0 is up to date on stable (its newest is 2.5.0).'
    )
    expect(screen.queryByRole('alert')).toBeNull()
  })
})
