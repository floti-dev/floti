import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { UpdateView } from './data'
import { BUILDBOX, fact, renderSettings, THIS_PC_AWAY } from './settings.testkit'
import { updateOutcome } from './UpdatesPage'

const view = (over: Partial<UpdateView> = {}): UpdateView => ({
  newest: '1.2.0',
  newer: false,
  checkedAt: new Date().toISOString(),
  failed: null,
  checking: false,
  unavailable: null,
  installing: null,
  installFailed: null,
  ...over
})
const NEWER = { newest: '1.3.0', newer: true }
const said = (): string => document.querySelector('[data-settings-update-outcome]')?.textContent ?? ''
const button = (name: string): HTMLElement | null => screen.queryByRole('button', { name })

describe('Settings > Updates', () => {
  it('says what this PC’s host found, the versions and when it looked', () => {
    const { rerender } = renderSettings({ section: 'updates', update: view() })
    expect(said()).toBe('Up to date')
    expect(['Installed version', 'Latest version', 'Last checked'].map((label) => fact(label))).toEqual(['1.2.0', '1.2.0', 'just now'])
    rerender({ update: view({ newest: null, checkedAt: null }) })
    expect(fact('Latest version')).toBe('Unknown')
  })

  it('rests what would ask a host that does not update, and offers no update there', () => {
    const { rerender } = renderSettings({ section: 'updates', update: view({ unavailable: 'readOnly', newest: null }) })
    expect(said()).toBe('Development builds skip update checks.')
    expect(button('Check now')).toHaveProperty('disabled', true)
    rerender({ update: view({ ...NEWER, unavailable: 'notStandalone' }) })
    expect(said()).toBe('This installation can’t update automatically.')
    expect(button('Update to 1.3.0')).toBeNull()
  })

  it('offers Update only while a newer release exists, saying that Floti closes, and follows its steps', async () => {
    const { props, rerender } = renderSettings({ section: 'updates', update: view() })
    expect(button('Update to 1.3.0')).toBeNull()
    rerender({ update: view(NEWER) })
    expect(screen.getByText('Floti closes during the update.')).toBeTruthy()
    await userEvent.click(button('Update to 1.3.0')!)
    expect(props.onInstallUpdate).toHaveBeenCalledTimes(1)

    rerender({ update: view({ ...NEWER, installing: { line: 'Downloading Floti-1.3.0-setup.exe.', waitingForApp: false } }) })
    expect(said()).toBe('Downloading Floti-1.3.0-setup.exe.')
    // A check now would find what the update is putting in place.
    expect([button('Update to 1.3.0'), button('Check now')].map((each) => (each as HTMLButtonElement).disabled)).toEqual([true, true])
    rerender({ update: view({ ...NEWER, installFailed: 'It does not match its signature.' }) })
    expect(said()).toBe('Update failed. It does not match its signature.')
    expect([button('Update to 1.3.0'), button('Check now')].map((each) => (each as HTMLButtonElement).disabled)).toEqual([false, false])
  })

  it('checks whatever the automatic setting says, and is busy only while a check is in flight', async () => {
    const { props, rerender } = renderSettings({ section: 'updates', updateCheck: false, update: view() })
    await userEvent.click(button('Check now')!)
    expect(props.onCheckForUpdate).toHaveBeenCalledTimes(1)
    expect(props.onUpdateCheckChange).not.toHaveBeenCalled()
    rerender({ updateChecking: true })
    expect(button('Check now')).toHaveProperty('disabled', true)
    expect(said()).toBe('Checking for updates…')
  })

  it('asks nothing of this PC’s host while it is lost, and still says how an update it runs goes', () => {
    const { rerender } = renderSettings({ section: 'updates', host: THIS_PC_AWAY, update: view(NEWER) })
    expect(said()).toBe('Unknown')
    expect(fact('Latest version')).toBe('Unknown')
    expect(button('Update to 1.3.0')).toBeNull()
    expect(button('Check now')).toHaveProperty('disabled', true)
    rerender({ update: view({ ...NEWER, installing: { line: 'Restarting the host.', waitingForApp: false } }) })
    expect(said()).toBe('Restarting the host.')
  })

  it('keeps Release notes open, to the same page, whatever the host said', async () => {
    const { props, rerender } = renderSettings({ section: 'updates' })
    for (const state of [{ update: null }, { update: view() }, { update: view({ failed: 'offline.' }) }, { update: view({ unavailable: 'readOnly' as const }) }]) {
      rerender(state)
      expect(button('Release notes')).toHaveProperty('disabled', false)
      expect(button('Release notes')?.getAttribute('title')).toBe(props.releasesUrl)
    }
    await userEvent.click(button('Release notes')!)
    expect(props.onOpenReleases).toHaveBeenCalledTimes(1)
  })

  it('switches the automatic updates, on another computer only that, with the way to its own update', async () => {
    const { props } = renderSettings({ section: 'updates', host: BUILDBOX, updateCheck: false })
    await userEvent.click(screen.getByRole('switch', { name: 'Install updates automatically' }))
    expect(props.onUpdateCheckChange).toHaveBeenCalledWith(true)
    expect(button('Check now')).toBeNull()
    expect(screen.getByText(/^Update buildbox in/)).toBeTruthy()
    await userEvent.click(button('Computers & phones')!)
    expect(props.onShowSection).toHaveBeenCalledWith('computers')
  })
})

describe('updateOutcome', () => {
  it('says each state in its order of things, and warns only of an update that was asked for and failed', () => {
    const cases: [UpdateView | null, boolean, string | null, string, string][] = [
      [null, false, null, 'unheard', 'Connecting to this PC…'],
      [null, false, 'It went away.', 'unheard', 'Couldn’t connect to this PC. It went away.'],
      [view({ unavailable: 'readOnly' }), true, null, 'unavailable', 'Development builds skip update checks.'],
      [view({ installing: { line: 'Waiting.', waitingForApp: true } }), true, null, 'installing', 'Waiting.'],
      [view(), true, null, 'checking', 'Checking for updates…'],
      [view({ failed: 'Offline.' }), false, null, 'unreachable', 'Couldn’t check for updates. Offline.'],
      [view({ failed: 'Offline.' }), false, 'Refused.', 'unreachable', 'Couldn’t connect to this PC. Refused.'],
      [view({ newest: null }), false, null, 'unasked', 'No checks yet'],
      [view(NEWER), false, null, 'newer', '1.3.0 available']
    ]
    for (const [update, checking, error, state, text] of cases) expect(updateOutcome(update, checking, error)).toEqual({ state, text, tone: 'todo' })
    expect(updateOutcome(view(), false).tone).toBe('ok')
    expect(updateOutcome(view({ installFailed: 'It ended with 2.' }), false).tone).toBe('warn')
  })
})
