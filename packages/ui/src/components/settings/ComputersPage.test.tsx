import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import type { HostTransport, LocalHostVersions } from '@floti/core/types'
import { SettingsPane } from '../SettingsPane'
import type { SettingsPaneProps } from './data'
import type { SettingsDevicesHost } from './devices'
import type { SettingsHost } from './HostInstall'
import { BUILDBOX, BUILDBOX_AWAY, fact, group, pickMore, renderSettings, settingsData } from './settings.testkit'

const show = (overrides: Partial<SettingsPaneProps> = {}) => renderSettings({ section: 'computers', ...overrides })
const row = (name: string): HTMLElement => screen.getByRole('listitem', { name })
const computer = (id: string, connection: SettingsHost['connection'], transport: HostTransport = { kind: 'ssh', target: `me@${id}` }): SettingsHost => ({
  host: { id, name: id, transport, system: { os: 'Linux', cpu: 'x86_64' } },
  connection
})
const menu = async (name: string): Promise<(string | null)[]> => {
  await userEvent.click(screen.getByRole('button', { name: `More for ${name}` }))
  const items = screen.getAllByRole('menuitem').map((item) => item.textContent)
  await userEvent.keyboard('{Escape}')
  return items
}

describe('Settings > Computers & phones: the computers', () => {
  it('S1: lists this PC and each other computer with its state and system, and picks one for every page', async () => {
    const { props } = show({ hosts: [computer('willow', { state: 'connected', version: '3.0.0' }), computer('cedar', { state: 'retrying' })], host: { ...BUILDBOX, id: 'willow', name: 'willow' } })
    expect(row('This PC').textContent).toContain('Connected')
    expect(row('willow').textContent).toContain('ConnectedLinux')
    expect(row('cedar').textContent).toContain('Reconnecting…')
    expect(within(row('willow')).getByRole('button', { name: /^willow/ }).getAttribute('aria-pressed')).toBe('true')
    await userEvent.click(within(row('cedar')).getByRole('button', { name: /^cedar/ }))
    expect(props.onPickHost).toHaveBeenLastCalledWith('cedar')
    await userEvent.click(within(row('This PC')).getByRole('button', { name: /^This PC/ }))
    expect(props.onPickHost).toHaveBeenLastCalledWith('local')
  })

  it('adds a computer, and says what for while there is none', async () => {
    const { props } = show()
    expect(screen.getByText('Add a computer to run sessions there.')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'Add computer' }))
    expect(props.onAddHost).toHaveBeenCalledTimes(1)
  })

  it('S1, S4: says under Details how a computer is reached, its host’s version and its system', async () => {
    show({ hosts: [computer('willow', { state: 'connected', version: '3.0.0' }, { kind: 'wsl', distro: 'Ubuntu', through: 'win-box' })] })
    await pickMore('willow', 'Details')
    expect(['Connection', 'Host version', 'System'].map((label) => fact(label, row('willow')))).toEqual(['ssh win-box wsl.exe -d Ubuntu', '3.0.0', 'Linux x86_64'])
    await pickMore('willow', 'Hide details')
    expect(row('willow').querySelector('dl')).toBeNull()
  })

  it('S8: forgets a computer from its menu, which offers Reconnect only while it is not connected', async () => {
    const { props } = show({ hosts: [computer('willow', { state: 'connected' }), computer('cedar', { state: 'failed', lastLine: 'refused' })] })
    expect(await menu('willow')).toEqual(['Details', 'Remove computer'])
    expect(await menu('cedar')).toEqual(['Reconnect', 'Details', 'Remove computer'])
    await pickMore('cedar', 'Reconnect')
    expect(props.onReconnectHost).toHaveBeenCalledWith('cedar')
    await pickMore('willow', 'Remove computer')
    expect(props.onRemoveHost).toHaveBeenCalledWith('willow')
  })

  it('S5: one whose ssh fails shows the last line unedited, the fix, the line to try by hand and Reconnect, and asks for no password', async () => {
    const { props } = show({ hosts: [computer('cedar', { state: 'failed', lastLine: 'me@cedar: Permission denied (publickey,password).' })] })
    const cedar = row('cedar')
    expect(cedar.textContent).toContain('Can’t connect')
    expect(cedar.querySelector('[data-settings-host-failed]')?.getAttribute('data-settings-host-failed')).toBe('password')
    expect(cedar.querySelector('[data-settings-host-last-line]')?.textContent).toBe('me@cedar: Permission denied (publickey,password).')
    expect(cedar.querySelector('[data-settings-host-try]')?.textContent).toBe('ssh me@cedar floti connect')
    expect(cedar.querySelector('input')).toBeNull()
    await userEvent.click(within(cedar).getByRole('button', { name: 'Reconnect' }))
    expect(props.onReconnectHost).toHaveBeenCalledWith('cedar')
  })

  it('S7, S18, S19: names what a key that changed, a missing host, one too old, one newer and one waiting for a sign-in need', () => {
    show({
      hosts: [
        computer('key', { state: 'keyChanged' }),
        computer('missing', { state: 'missing', lastLine: 'sh: 1: floti: not found' }, { kind: 'command', program: 'wsl.exe', args: ['-d', 'Ubuntu', '--'] }),
        computer('old', { state: 'tooOld', host: '0.9', client: '1.0' }),
        computer('newer', { state: 'newer', host: '2.0', client: '1.0' }),
        computer('later', { state: 'startsAtSignIn' })
      ]
    })
    const buttons = (name: string): (string | null)[] =>
      within(row(name))
        .getAllByRole('button')
        .slice(2)
        .map((each) => each.textContent)
    expect(row('key').textContent).toContain('Key changed')
    expect(row('key').textContent).toContain('Verify the new key before removing and adding key again.')
    expect(row('missing').textContent).toContain('Host missing')
    expect(row('missing').querySelector('[data-settings-host-try]')?.textContent).toBe('wsl.exe -d Ubuntu -- floti connect')
    expect(buttons('missing')).toEqual(['Install host', 'Reconnect'])
    expect(row('old').textContent).toContain('Host needs an update')
    expect(buttons('old')).toEqual(['Update host'])
    expect(row('newer').textContent).toContain('Update Floti on this PC to connect.')
    expect(buttons('newer')).toEqual([])
    expect(row('later').textContent).toContain('Starts at next sign-in on later')
    expect(row('later').textContent).not.toContain('Can’t connect')
  })
})

describe('Settings > Computers & phones: this PC', () => {
  const versions = (older: LocalHostVersions['older'], host: string, desktop: string): LocalHostVersions =>
    older === 'host' ? { older, host, desktop, beforeRestart: false } : { older, host, desktop }

  it('S9: names both versions of an older host and offers the restart that updates it', async () => {
    const onRestart = vi.fn()
    show({ localHost: { versions: versions('host', '2.4.0', '2.4.1'), onRestart } })
    expect(row('This PC').textContent).toContain('Update available')
    expect(row('This PC').querySelector('[data-settings-local-host-versions]')?.textContent).toMatch(/Desktop 2\.4\.1.*Host 2\.4\.0/)
    await userEvent.click(screen.getByRole('button', { name: 'Restart host to update' }))
    expect(onRestart).toHaveBeenCalledTimes(1)
  })

  it('S8: a desktop behind its host is said to need the update, with no restart offered', () => {
    show({ localHost: { versions: versions('desktop', 'protocol 2.2', 'protocol 2.0'), onRestart: vi.fn() } })
    expect(row('This PC').textContent).toContain('Desktop app needs an update')
    expect(screen.queryByRole('button', { name: 'Restart host to update' })).toBeNull()
  })

  it('says it cannot be reached while it cannot', () => {
    show({ localAway: true })
    expect(row('This PC').textContent).toContain('Can’t connect')
  })

  it('stops its host through the question, and names the host’s log file', async () => {
    const path = 'C:\\Users\\me\\AppData\\Local\\Floti\\logs\\host.log'
    const { props } = show({ hostLogFile: path })
    await pickMore('This PC', 'Stop host')
    expect(props.onStopHost).toHaveBeenCalledTimes(1)
    await pickMore('This PC', 'Details')
    expect(within(row('This PC')).getByText(path)).toBeTruthy()
    await userEvent.click(within(row('This PC')).getByRole('button', { name: 'Copy path' }))
    expect(props.onCopy).toHaveBeenCalledWith(path)
  })
})

describe('Settings > Computers & phones: phones and devices', () => {
  const ME = { fingerprint: 'SHA256:me', name: 'my-desktop', away: false, since: '2026-11-03T08:00:00Z' }
  const LAPTOP = { fingerprint: 'SHA256:laptop', name: 'laptop', away: true, since: '2026-11-03T09:15:00Z' }
  const PIXEL = { id: 'SHA256:pixel', name: 'Pixel', lastSeen: '2026-11-02T08:00:00Z' }
  const HERE: SettingsDevicesHost = {
    id: 'local',
    name: 'This PC',
    thisComputer: true,
    thisDevice: ME.fingerprint,
    attached: [ME, LAPTOP],
    phones: [PIXEL],
    error: null
  }
  const devices = (host: Partial<SettingsDevicesHost> = {}, over: Partial<SettingsPaneProps['devices']> = {}): SettingsPaneProps['devices'] => ({
    ...settingsData().devices,
    hosts: [{ ...HERE, ...host }],
    ...over
  })

  it('lists the picked computer’s phones, connected or away, once each, and Remove phone asks its host', async () => {
    const onRemovePhone = vi.fn(async () => 'The disk is full.')
    show({ devices: devices({ phones: [PIXEL, { id: LAPTOP.fingerprint, name: 'laptop', lastSeen: LAPTOP.since }] }, { onRemovePhone }) })
    expect(within(group('Phones on This PC')).getAllByRole('listitem').map((each) => each.getAttribute('aria-label'))).toEqual(['Pixel', 'laptop'])
    // Only this device is left beside them.
    expect(screen.queryByRole('region', { name: 'Connected devices' })).toBeNull()
    expect(row('Pixel').textContent).toMatch(/Offline.*Last seen/)
    expect(await menu('Pixel')).toEqual(['Details', 'Remove phone'])
    expect(row('laptop').textContent).toMatch(/Connected.*Since/)
    expect(await menu('laptop')).toEqual(['Details', 'Disconnect', 'Remove phone'])
    await pickMore('Pixel', 'Remove phone')
    expect(onRemovePhone).toHaveBeenCalledWith('local', PIXEL.id)
    expect((await within(row('Pixel')).findByRole('alert')).textContent).toBe('The disk is full.')
  })

  it('S12, S14: lists the other devices attached, this one marked with no Disconnect, and closes another’s connections', async () => {
    const onDisconnect = vi.fn(async () => 'laptop is gone.')
    show({ devices: devices({}, { onDisconnect }) })
    expect(within(group('Connected devices')).getAllByRole('listitem').map((each) => each.getAttribute('aria-label'))).toEqual(['my-desktop', 'laptop'])
    expect(row('my-desktop').textContent).toContain('This device')
    expect(await menu('my-desktop')).toEqual(['Details'])
    await pickMore('laptop', 'Details')
    expect(['From', 'Fingerprint'].map((label) => fact(label, row('laptop')))).toEqual(['Remote', 'SHA256:laptop'])
    await pickMore('laptop', 'Disconnect')
    expect(onDisconnect).toHaveBeenCalledWith('local', LAPTOP)
    await waitFor(() => expect(within(row('laptop')).getByRole('alert').textContent).toBe('laptop is gone.'))
  })

  it('adds a phone to the picked computer, where its host knows how', async () => {
    const renderAddPhone = (host: string, onClose: () => void) => <button onClick={onClose}>{`adding to ${host}`}</button>
    const { rerender } = show({ devices: devices({ phones: [] }, { renderAddPhone }) })
    expect(screen.getByText('No phones')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'Add phone' }))
    await userEvent.click(screen.getByRole('button', { name: 'adding to local' }))
    expect(screen.queryByText('adding to local')).toBeNull()
    rerender({ devices: devices({ phones: null }) })
    expect(screen.queryByRole('button', { name: 'Add phone' })).toBeNull()
    expect(screen.getByText('Update the host to add phones.')).toBeTruthy()
  })

  it('tells not said yet, cannot be shown and out of reach apart', () => {
    const { rerender } = show({ devices: devices({ attached: null }) })
    expect(screen.getByText('Loading devices…')).toBeTruthy()
    rerender({ devices: devices({ attached: null, error: 'The host closed the connection.' }) })
    expect(screen.getByText('The host closed the connection.')).toBeTruthy()
    rerender({ host: BUILDBOX_AWAY, devices: devices() })
    expect(within(group('Phones on buildbox')).getByText('Unknown')).toBeTruthy()
  })
})

describe('Settings > Computers & phones: the way in', () => {
  it('switches the access from any network, and says how it stands only while it is on', async () => {
    const { props, rerender } = show()
    await userEvent.click(screen.getByRole('switch', { name: 'Allow phone access from any network' }))
    expect(props.reach?.onChange).toHaveBeenCalledWith({ reachAnywhere: true })
    expect(screen.queryByRole('button', { name: 'New address' })).toBeNull()
    rerender({ reach: { ...props.reach!, anywhere: true, joined: true } })
    expect(screen.getByText('Relay connected')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'New address' }))
    expect(props.reach?.onNewAddress).toHaveBeenCalledTimes(1)
  })

  it('takes a relay and a port', async () => {
    const { props } = show()
    await userEvent.type(screen.getByRole('textbox', { name: 'Relay' }), ' https://relay.example {Enter}')
    expect(props.reach?.onChange).toHaveBeenLastCalledWith({ reachRelay: 'https://relay.example' })
    const port = screen.getByRole('textbox', { name: 'SSH port' })
    await userEvent.clear(port)
    await userEvent.type(port, '2222{Enter}')
    expect(props.reach?.onChange).toHaveBeenLastCalledWith({ reachSshPort: 2222 })
  })

  it('says what is in its way, and why a change was not kept', async () => {
    const reach = settingsData().reach!
    show({ reach: { ...reach, anywhere: true, problem: 'No socket.', onNewAddress: async () => 'The disk is full.' } })
    expect(screen.getByText('No socket.')).toBeTruthy()
    await userEvent.click(screen.getByRole('button', { name: 'New address' }))
    expect((await screen.findByRole('alert')).textContent).toBe('Couldn’t save this change. The disk is full.')
  })

  it('says whether web pages are shared and opens that page, Unknown while the computer is away', async () => {
    const { props, rerender } = show({ sharing: { ...settingsData().sharing!, on: true } })
    const sharing = document.querySelector<HTMLElement>('[data-settings-row=sharing]')!
    expect(sharing.textContent).toContain('On')
    await userEvent.click(screen.getByRole('button', { name: 'Manage web sharing' }))
    expect(props.onShowSection).toHaveBeenCalledWith('sharing')
    rerender({ host: BUILDBOX_AWAY })
    expect(sharing.textContent).toContain('Unknown')
  })
})

describe('Settings > Computers & phones > Web sharing', () => {
  const sharing = settingsData().sharing!
  const page = (over: Partial<SettingsPaneProps>) => <SettingsPane {...settingsData({ section: 'sharing', ...over })} />

  it('says who can open a page and that the name becomes public, and switches it on', async () => {
    const onChange = vi.fn(async () => 'The disk is full.')
    render(page({ sharing: { ...sharing, onChange } }))
    expect(screen.getByText(/links anyone can open.*this computer’s name publicly/)).toBeTruthy()
    await userEvent.click(screen.getByRole('switch', { name: 'Share web pages with your tailnet' }))
    expect(onChange).toHaveBeenCalledWith(true)
    expect((await screen.findByRole('alert')).textContent).toBe('Couldn’t save this change. The disk is full.')
  })

  it('says what is in its way only while it is on', () => {
    const problem = 'HTTPS is off in your tailnet.'
    const { rerender } = render(page({ sharing: { ...sharing, on: true, problem } }))
    expect(screen.getByText(problem)).toBeTruthy()
    rerender(page({ sharing: { ...sharing, problem } }))
    expect(screen.queryByText(problem)).toBeNull()
  })
})
