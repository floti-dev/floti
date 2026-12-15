import { describe, expect, it } from 'vitest'
import {
  chooseSource,
  compareVersions,
  describeInstallFailure,
  describeUnsettledUpdate,
  UPDATE_UP_TO_DATE_EXIT,
  FLOTI_UPDATE_SINCE,
  hasFlotiUpdate,
  hostFlotiOlder,
  hostUpdatePlan,
  welcomedHostUpdatePlan,
  flotiUpdateWorkingLine,
  olderHostSentence,
  parseProtocol,
  installFolderFor,
  parseStandaloneProbe,
  standaloneProbeLine,
  judgeProtocol,
  localHostVersions,
  localHostVersionsSentence,
  parseShortVersion,
  parseSums,
  parseSystemLine,
  parseVersionLine,
  restartHostConfirmTone,
  restartHostDetail,
  restartHostQuestion,
  saysDownloadNotFound,
  saysNotFound
} from './hostInstall'
import type { InstallOffer } from './hostInstall'
import { flotiLine, flotiPathProblem, remoteHostsProblem } from './hosts'

describe('what a host’s computer answers', () => {
  it('reads floti’s version line: its version, protocol, OS and CPU', () => {
    expect(parseVersionLine('floti 2.6.0 protocol 1.0 linux x64\n')).toEqual({
      version: '2.6.0',
      protocol: '1.0',
      protocolNumbers: { major: 1, minor: 0 },
      os: 'linux',
      cpu: 'x64'
    })
    expect(parseVersionLine('Welcome to build-box\nfloti 2.4.1-preview.6 protocol 1.2 windows arm64\r\n')?.protocol).toBe(
      '1.2'
    )
    expect(parseVersionLine('floti 0.1.0')).toBeNull()
    expect(parseShortVersion('floti 0.1.0\n')).toBe('0.1.0')
  })

  it('S8: names the OS and CPU uname or Windows’ cmd gives, in that computer’s own words', () => {
    expect(parseSystemLine('Linux x86_64\n')).toEqual({ os: 'linux', cpu: 'x64', label: 'Linux · x86_64' })
    expect(parseSystemLine('Darwin arm64')).toEqual({ os: 'macos', cpu: 'arm64', label: 'macOS · arm64' })
    expect(parseSystemLine('Linux aarch64')).toEqual({ os: 'linux', cpu: 'arm64', label: 'Linux · aarch64' })
    expect(parseSystemLine('Windows_NT AMD64\r\n')).toEqual({ os: 'windows', cpu: 'x64', label: 'Windows · AMD64' })
    expect(parseSystemLine('MINGW64_NT-10.0-26100 x86_64')?.os).toBe('windows')
    expect(parseSystemLine('FreeBSD arm64')).toEqual({ os: null, cpu: 'arm64', label: 'FreeBSD · arm64' })
    // A shell that is neither leaves cmd's variables as they are.
    expect(parseSystemLine('%OS% %PROCESSOR_ARCHITECTURE%')).toBeNull()
    expect(parseSystemLine('')).toBeNull()
  })

  it('tells a login with no floti from any other failure', () => {
    expect(saysNotFound(127, 'sh: 1: floti: not found')).toBe(true)
    expect(saysNotFound(1, 'bash: line 1: floti: command not found')).toBe(true)
    expect(
      saysNotFound(
        1,
        "'floti' is not recognized as an internal or external command,\noperable program or batch file."
      )
    ).toBe(true)
    expect(saysNotFound(null, 'sh: 1: floti: not found')).toBe(true)
    expect(saysNotFound(255, 'ssh: Could not resolve hostname lab: Name or service not known')).toBe(false)
    expect(saysNotFound(255, 'Warning: Identity file id not accessible: No such file or directory')).toBe(false)
    expect(saysNotFound(3, 'floti connect: no Floti host is running there.')).toBe(false)
  })
})

describe('P6: whether this Floti can talk to the floti there', () => {
  const ours = { major: 1, minor: 2 }
  it('accepts its own protocol and a host one minor ahead', () => {
    expect(judgeProtocol({ major: 1, minor: 2 }, ours)).toBe('ok')
    expect(judgeProtocol({ major: 1, minor: 3 }, ours)).toBe('ok')
  })
  it('S13: a host behind this Floti is too old, to be updated there', () => {
    expect(judgeProtocol({ major: 1, minor: 1 }, ours)).toBe('tooOld')
    expect(judgeProtocol({ major: 0, minor: 9 }, ours)).toBe('tooOld')
  })
  it('S19: a host further ahead is newer, and this Floti is the one to update', () => {
    expect(judgeProtocol({ major: 1, minor: 4 }, ours)).toBe('newer')
    expect(judgeProtocol({ major: 2, minor: 0 }, ours)).toBe('newer')
  })
})

describe('which floti goes to a computer', () => {
  const sums = parseSums(
    [
      `${'a'.repeat(64)}  floti-2.6.0-linux-x64`,
      `${'B'.repeat(64)} *floti-2.6.0-windows-arm64.exe`,
      'not a sum line'
    ].join('\n')
  )
  const linux = { os: 'linux' as const, cpu: 'x64', label: 'Linux · x86_64' }

  it('reads sha256sum’s list, in text or binary mode', () => {
    expect([...sums]).toEqual([
      ['floti-2.6.0-linux-x64', 'a'.repeat(64)],
      ['floti-2.6.0-windows-arm64.exe', 'b'.repeat(64)]
    ])
  })

  it('S10: this Floti’s own floti when that computer’s OS and CPU are this PC’s', () => {
    expect(
      chooseSource({ system: linux, desktop: { platform: 'linux', arch: 'x64' }, ownBuild: true, version: '2.6.0', sums: null })
    ).toEqual({ how: 'copy' })
  })

  it('S11: the release’s build for that target, with the SHA-256 this Floti carries for it, when they differ', () => {
    expect(
      chooseSource({ system: linux, desktop: { platform: 'win32', arch: 'x64' }, ownBuild: true, version: '2.6.0', sums })
    ).toEqual({ how: 'download', file: 'floti-2.6.0-linux-x64', sha256: 'a'.repeat(64) })
    const windowsArm = { os: 'windows' as const, cpu: 'arm64', label: 'Windows · ARM64' }
    expect(
      chooseSource({ system: windowsArm, desktop: { platform: 'darwin', arch: 'arm64' }, ownBuild: true, version: '2.6.0', sums })
    ).toEqual({ how: 'download', file: 'floti-2.6.0-windows-arm64.exe', sha256: 'b'.repeat(64) })
  })

  it('S12: none for an OS or CPU no floti is built for, or with no published floti and a computer this build does not fit', () => {
    const freebsd = { os: null, cpu: 'arm64', label: 'FreeBSD · arm64' }
    const none = chooseSource({ system: freebsd, desktop: { platform: 'linux', arch: 'arm64' }, ownBuild: true, version: '2.6.0', sums })
    expect(none).toEqual({ how: 'none', reason: 'The Floti host isn’t available for FreeBSD · arm64 yet.' })
    const macX64 = { os: 'macos' as const, cpu: 'x64', label: 'macOS · x86_64' }
    expect(chooseSource({ system: macX64, desktop: { platform: 'win32', arch: 'x64' }, ownBuild: true, version: '2.6.0', sums }).how).toBe(
      'none'
    )
    const dev = chooseSource({ system: linux, desktop: { platform: 'win32', arch: 'x64' }, ownBuild: true, version: '2.6.0', sums: null })
    expect(dev).toEqual({
      how: 'none',
      reason: 'Floti 2.6.0 has no published host to send, and the host included with this app isn’t for Linux · x86_64.'
    })
  })

  it('puts floti in the user’s own folder there', () => {
    expect(installFolderFor('linux')).toBe('~/.local/bin')
    expect(installFolderFor('macos')).toBe('~/.local/bin')
    expect(installFolderFor('windows')).toBe('%LOCALAPPDATA%\\Programs\\Floti\\bin')
  })

  it('looks for floti where the install scripts put it, for a login whose PATH has no such folder', () => {
    expect(standaloneProbeLine('macos')).toBe('echo "$HOME/.local/bin/floti" && "$HOME/.local/bin/floti" version')
    expect(standaloneProbeLine('linux')).toBe(standaloneProbeLine('macos'))
    expect(standaloneProbeLine('windows')).toBe(
      'echo %LOCALAPPDATA%\\Programs\\Floti\\bin\\floti.exe&& "%LOCALAPPDATA%\\Programs\\Floti\\bin\\floti.exe" version'
    )
    expect(parseStandaloneProbe('/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n')).toEqual({
      path: '/Users/me/.local/bin/floti',
      found: { version: '3.0.0', protocol: '3.0', protocolNumbers: { major: 3, minor: 0 }, os: 'macos', cpu: 'arm64' }
    })
    // cmd's echo ends its line with a space and a CR.
    expect(
      parseStandaloneProbe('C:\\Users\\me\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe \r\nfloti 3.0.0 protocol 3.0 windows x64\r\n')
        ?.path
    ).toBe('C:\\Users\\me\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe')
    // Only the path, as when nothing is there; or a login's own line first.
    expect(parseStandaloneProbe('/Users/me/.local/bin/floti\n')).toBeNull()
    expect(parseStandaloneProbe('Welcome!\n/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n')).toBeNull()
  })

  it('S15: names the step that failed, and says a floti that was there still works', () => {
    expect(describeInstallFailure('install', 'build-box', '~/.local/bin')).toEqual({
      title: 'Installing the Floti host on build-box failed',
      fix: 'Nothing replaced the host that was there. Check that ~/.local/bin on build-box can be written to, then try again.'
    })
    expect(describeInstallFailure('stop', 'build-box', '~/.local/bin').fix).toContain('its sessions are still running')
    expect(describeInstallFailure('update', 'build-box', '~/.local/bin')).toEqual({
      title: 'The host update failed on build-box',
      fix: 'Nothing is replaced until every download has passed its checks, and its sessions keep running. To see all of the update’s output, run floti update in a terminal on build-box, then try again.'
    })
  })
})

describe('a download that answers 404', () => {
  const folder = '~/.local/bin'

  it('says that version has no published floti and to update Floti on this PC, never to check the network', () => {
    const said = [
      'curl: (22) The requested URL returned error: 404',
      'could not download https://github.com/floti-dev/floti/releases/download/v3.0.0/floti-3.0.0-linux-x64.'
    ].join('\n')
    const words = describeInstallFailure('install', 'build-box', folder, { said, version: '3.0.0' })
    expect(words).toEqual({
      title: 'The Floti host 3.0.0 has no published build to download',
      fix: 'Update the Floti desktop app on this computer, then try again.'
    })
    expect(JSON.stringify(words)).not.toMatch(/github|reaches/i)
  })

  it('reads PowerShell’s 404 the same way', () => {
    const said = 'Exception calling "DownloadFile": "The remote server returned an error: (404) Not Found."'
    expect(describeInstallFailure('install', 'win-box', folder, { said, version: '3.0.0' }).title).toBe(
      'The Floti host 3.0.0 has no published build to download'
    )
  })

  it('reads the last line when nothing more was written, as install.ps1 writes one line on Windows', () => {
    const lastLine = 'Exception calling "DownloadFile": "The remote server returned an error: (404) Not Found."'
    expect(describeInstallFailure('install', 'win-box', folder, { lastLine, version: '3.0.0' })).toEqual({
      title: 'The Floti host 3.0.0 has no published build to download',
      fix: 'Update the Floti desktop app on this computer, then try again.'
    })
    // What was said wins over the last line.
    expect(
      describeInstallFailure('install', 'win-box', folder, { said: 'curl: (6) no', lastLine, version: '3.0.0' }).title
    ).toBe('Installing the Floti host on win-box failed')
  })

  it('reads wget’s 404, GNU’s ERROR 404 and busybox’s 404 Not Found', () => {
    expect(saysDownloadNotFound('2026-11-16 12:00:00 ERROR 404: Not Found.')).toBe(true)
    expect(saysDownloadNotFound('wget: server returned error: HTTP/1.1 404 Not Found')).toBe(true)
    expect(saysDownloadNotFound('Connecting to example.test (1.2.3.4:443)\nwget: server returned error: HTTP/1.1 404 Not Found')).toBe(true)
    expect(saysDownloadNotFound('wget: unable to resolve host address ‘github.com’')).toBe(false)
  })

  it('is told apart from a download that failed for another reason', () => {
    expect(saysDownloadNotFound('curl: (6) Could not resolve host: github.com')).toBe(false)
    expect(saysDownloadNotFound('floti was installed, but /opt/404/floti is not where it should be.')).toBe(false)
    expect(saysDownloadNotFound('curl: (22) The requested URL returned error: 404')).toBe(true)
    const other = describeInstallFailure('install', 'build-box', folder, {
      said: 'curl: (6) Could not resolve host: github.com',
      version: '3.0.0'
    })
    expect(other.title).toBe('Installing the Floti host on build-box failed')
  })

  it('applies to the install step only', () => {
    const said = 'curl: (22) The requested URL returned error: 404'
    expect(describeInstallFailure('setup', 'build-box', folder, { said, version: '3.0.0' }).title).toBe(
      'The Floti host is installed on build-box, but its setup failed'
    )
  })
})

describe('an older floti on another computer, and floti update there', () => {
  it('has floti update from protocol 3.1 on, the first that serves update:install', () => {
    expect(FLOTI_UPDATE_SINCE).toEqual({ major: 3, minor: 1 })
    expect(hasFlotiUpdate({ major: 3, minor: 1 })).toBe(true)
    expect(hasFlotiUpdate({ major: 3, minor: 4 })).toBe(true)
    expect(hasFlotiUpdate({ major: 4, minor: 0 })).toBe(true)
    expect(hasFlotiUpdate({ major: 3, minor: 0 })).toBe(false)
    expect(hasFlotiUpdate({ major: 2, minor: 9 })).toBe(false)
  })

  it('reads a protocol as floti version names it back into its numbers', () => {
    expect(parseProtocol('3.1')).toEqual({ major: 3, minor: 1 })
    expect(parseProtocol(' 12.0 ')).toEqual({ major: 12, minor: 0 })
    expect(parseProtocol('3')).toBeNull()
    expect(parseProtocol('unknown')).toBeNull()
  })

  it('says how a floti update that ended unsettled ended, never as a failure', () => {
    expect(UPDATE_UP_TO_DATE_EXIT).toBe(4)
    expect(describeUnsettledUpdate('upToDate', 'build-box')).toEqual({
      title: 'The Floti host on build-box is up to date on its channel',
      fix: 'Nothing was replaced and no session ended. To use the host version included with this app instead, install it on build-box.'
    })
    expect(describeUnsettledUpdate('stoppedWaiting', 'build-box').title).toBe(
      'Floti stopped waiting for the update on build-box'
    )
    expect(describeUnsettledUpdate('stoppedWaiting', 'build-box').fix).toContain('The update may still be running.')
    expect(describeUnsettledUpdate('unconfirmed', 'build-box').title).toBe(
      'Floti couldn’t confirm the update on build-box'
    )
  })

  it('names both versions for a connected host whose floti is older', () => {
    expect(olderHostSentence('build-box', '2.5.0', '2.6.0')).toBe(
      'The Floti host on build-box is version 2.5.0. This app includes 2.6.0.'
    )
  })

  it('starts a floti update with the floti it replaces, the one it installs and the sessions it ends', () => {
    const offer: InstallOffer = {
      system: { os: 'linux', cpu: 'x64', label: 'Linux · x86_64' },
      found: { version: '2.5.0', protocol: '3.1' },
      action: 'update',
      how: 'flotiUpdate',
      via: 'connection',
      updatesTo: '2.6.0',
      version: '2.6.0',
      folder: '~/.local/bin',
      sessions: 0,
      talks: true
    }
    expect(flotiUpdateWorkingLine('build-box', offer)).toBe(
      'Updating the Floti host on build-box from 2.5.0 to 2.6.0, the newest on its channel…'
    )
    expect(flotiUpdateWorkingLine('build-box', { ...offer, via: 'login', updatesTo: null, sessions: null })).toBe(
      'Updating the Floti host on build-box from 2.5.0 to the newest on its channel…'
    )
    expect(flotiUpdateWorkingLine('build-box', { ...offer, sessions: 3 })).toBe(
      'Updating the Floti host on build-box from 2.5.0 to 2.6.0, the newest on its channel, ending 3 sessions, which are offered back when it starts…'
    )
  })
})

describe('S16: the floti a host keeps by its full path', () => {
  it('starts every line with it, quoted as the bridge quotes it', () => {
    expect(flotiLine(undefined, 'version')).toBe('floti version')
    expect(flotiLine('/home/me/.local/bin/floti', 'setup')).toBe('/home/me/.local/bin/floti setup')
    expect(flotiLine('C:\\Users\\Me Too\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe', 'version')).toBe(
      '"C:\\Users\\Me Too\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe" version'
    )
  })

  it('keeps only a full path a shell reads as one word, as the bridge does', () => {
    expect(flotiPathProblem('/home/me/.local/bin/floti')).toBeNull()
    expect(flotiPathProblem('C:/Users/me/floti.exe')).toBeNull()
    expect(flotiPathProblem('.local/bin/floti')).toContain('not a full path')
    expect(flotiPathProblem('/home/$USER/floti')).toContain('a character a shell')
    const host = { id: 'h', name: 'build-box', transport: { kind: 'ssh' as const, target: 'build-box' } }
    expect(remoteHostsProblem([{ ...host, floti: '/home/me/.local/bin/floti' }])).toBeNull()
    expect(remoteHostsProblem([{ ...host, floti: 'floti' }])).toContain('expected the floti path for "build-box"')
  })
})

describe('S9: whether this PC’s host runs an older floti than this Floti', () => {
  it('orders releases by their numbers, and a prerelease before its release', () => {
    expect(compareVersions('2.4.0', '2.4.1')).toBe(-1)
    expect(compareVersions('2.10.0', '2.9.9')).toBe(1)
    expect(compareVersions('2.4.1-preview.7', '2.4.1')).toBe(-1)
    expect(compareVersions('2.4.1-preview.7', '2.4.1-preview.10')).toBe(-1)
    expect(compareVersions('2.4.1-preview.7', '2.4.0')).toBe(1)
    expect(compareVersions('2.4.1-preview', '2.4.1-preview.1')).toBe(-1)
    expect(compareVersions('2.4.1-1', '2.4.1-alpha')).toBe(-1)
    expect(compareVersions('2.4.1+build.3', '2.4.1')).toBe(0)
  })

  it('S9: a host on an earlier floti, a prerelease included, is older', () => {
    expect(hostFlotiOlder('2.4.0', '2.4.1')).toBe(true)
    expect(hostFlotiOlder('2.4.1-preview.6', '2.4.1-preview.7')).toBe(true)
  })

  it('S10: the same floti, a newer one, or one that does not read is never older', () => {
    expect(hostFlotiOlder('2.4.1-preview.7', '2.4.1-preview.7')).toBe(false)
    expect(hostFlotiOlder('2.5.0', '2.4.1')).toBe(false)
    expect(hostFlotiOlder('dev', '2.4.1')).toBe(false)
    expect(compareVersions('dev', '2.4.1')).toBeNull()
  })
})

describe('S12 and S13: the restart question says first what ends', () => {
  it('S12: a host whose sessions the carried floti takes over says no session ends', () => {
    const offer = { hostVersion: '2.4.0', sessions: 3, ends: 0 }
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update the host on this computer to 2.4.1? No session ends.')
    expect(restartHostDetail(offer)).toContain('keeps running, with its screen')
  })

  it('S13: one whose keeper the carried floti cannot speak to names how many sessions end', () => {
    const offer = { hostVersion: '2.4.0', sessions: 2, ends: 2 }
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update the host on this computer to 2.4.1 and end 2 sessions?')
    expect(restartHostQuestion({ ...offer, sessions: 1, ends: 1 }, '2.4.1')).toBe(
      'Update the host on this computer to 2.4.1 and end 1 session?'
    )
    expect(restartHostDetail(offer)).toContain('one chance to resume them')
  })

  it('S15 and S16: a protocol-1.x host is asked as ending no session, and says every session and terminal keeps running', () => {
    const offer = { hostVersion: 'protocol 1.4', sessions: null, ends: 0 }
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update the host on this computer to 2.4.1? No session ends.')
    const detail = restartHostDetail(offer)
    expect(detail).toContain('The host runs Floti protocol 1.4, from before host restarts could be asked for')
    expect(detail).toContain('Sessions and terminals keep running in their tabs')
    expect(detail).not.toMatch(/History|notification-area|Stop host/)
    expect(restartHostConfirmTone(offer)).toBe('primary')
  })

  it('S16: the confirm is the ordinary button when the restart ends no session, the danger one when it ends some', () => {
    expect(restartHostConfirmTone({ hostVersion: '2.4.0', sessions: 3, ends: 0 })).toBe('primary')
    expect(restartHostConfirmTone({ hostVersion: '2.4.0', sessions: 3, ends: 3 })).toBe('danger')
  })
})

describe('which of this PC’s host and this Floti is behind', () => {
  it('S7: a refusal saying to update the host marks this PC’s host older, naming both protocols', () => {
    expect(
      localHostVersions({ refused: { host: { major: 2, minor: 0 }, client: { major: 2, minor: 1 }, update: 'host' } }, '2.5.0')
    ).toEqual({ older: 'host', host: 'protocol 2.0', desktop: 'protocol 2.1', beforeRestart: false })
  })

  it('S8: a refusal saying to update the client says this Floti is the one behind', () => {
    expect(
      localHostVersions({ refused: { host: { major: 2, minor: 2 }, client: { major: 2, minor: 0 }, update: 'client' } }, '2.4.1')
    ).toEqual({ older: 'desktop', host: 'protocol 2.2', desktop: 'protocol 2.0' })
  })

  it('S17: a host on protocol 1.x is older and from before the restart could be asked for', () => {
    expect(
      localHostVersions({ refused: { host: { major: 1, minor: 4 }, client: { major: 2, minor: 0 }, update: 'host' } }, '2.4.1')
    ).toEqual({ older: 'host', host: 'protocol 1.4', desktop: 'protocol 2.0', beforeRestart: true })
  })

  it('S9: a welcome naming an earlier floti marks the host older; S10: the same floti, nothing', () => {
    expect(localHostVersions({ hostVersion: '2.4.1-preview.6' }, '2.4.1-preview.7')).toEqual({
      older: 'host',
      host: '2.4.1-preview.6',
      desktop: '2.4.1-preview.7',
      beforeRestart: false
    })
    expect(localHostVersions({ hostVersion: '2.4.1-preview.7' }, '2.4.1-preview.7')).toBeNull()
  })
})

describe('what is said of this PC’s host’s version', () => {
  it('S9: an older host names both flotis and offers the restart', () => {
    expect(localHostVersionsSentence({ older: 'host', host: '2.4.0', desktop: '2.4.1', beforeRestart: false })).toBe(
      'The host on this computer runs floti 2.4.0. This app includes floti 2.4.1. Restart the host to review which sessions will end before it updates.'
    )
  })

  it('S8: a Floti behind its host is told to update Floti on this PC', () => {
    expect(localHostVersionsSentence({ older: 'desktop', host: 'protocol 2.2', desktop: 'protocol 2.0' })).toContain(
      'runs Floti protocol 2.2, newer than this Floti desktop (Floti protocol 2.0), so Floti cannot connect to it. Update the Floti desktop app on this computer.'
    )
  })

  it('S17: a host on protocol 1.x names both versions and says Restart host to update keeps every session and terminal running', () => {
    const sentence = localHostVersionsSentence({
      older: 'host',
      host: 'protocol 1.4',
      desktop: 'protocol 2.0',
      beforeRestart: true
    })
    expect(sentence).toBe(
      'The host on this computer runs Floti protocol 1.4. This app includes Floti protocol 2.0. Restart the host to update it. Your sessions and terminals will stay open.'
    )
    expect(sentence).not.toMatch(/History|notification-area|Stop host/)
  })
})

describe('whether Floti restarts this PC’s host onto the floti it would start', () => {
  const ours = { major: 4, minor: 1 }
  const older = { host: { major: 3, minor: 1 }, client: ours, update: 'host' as const }
  const path = '/opt/floti tools/floti'

  it('restarts an older host onto a floti that speaks this Floti’s protocol, or the one after it', () => {
    expect(hostUpdatePlan(older, { path, versionLine: 'floti 3.0.0-preview.1 protocol 4.1 windows x64' }, ours)).toEqual({
      kind: 'restart',
      to: '3.0.0-preview.1'
    })
    expect(hostUpdatePlan(older, { path, versionLine: 'floti 3.1.0 protocol 4.2 windows x64\n' }, ours)).toEqual({
      kind: 'restart',
      to: '3.1.0'
    })
    // The manual restart of a host that welcomed this Floti, with an older floti, follows the same rule.
    expect(hostUpdatePlan(null, { path, versionLine: 'floti 3.0.0 protocol 4.1 linux arm64' }, ours)).toEqual({
      kind: 'restart',
      to: '3.0.0'
    })
  })

  it('restarts nothing onto a floti that speaks the old protocol, naming its path, version and protocol', () => {
    const plan = hostUpdatePlan(older, { path, versionLine: 'floti 2.4.1-preview.11 protocol 3.1 windows x64' }, ours)
    expect(plan).toEqual({
      kind: 'cannot',
      sentence:
        'Floti did not restart the host on this computer: the floti at /opt/floti tools/floti is 2.4.1-preview.11 and speaks protocol 3.1, older than this Floti desktop (4.1), so a host it starts would refuse it too. Put a floti that speaks protocol 4.1 there.'
    })
  })

  it('restarts nothing onto a floti too far ahead, and says to update Floti', () => {
    const plan = hostUpdatePlan(older, { path, versionLine: 'floti 4.0.0 protocol 5.0 windows x64' }, ours)
    expect(plan.kind).toBe('cannot')
    expect(plan.kind === 'cannot' && plan.sentence).toMatch(/is 4\.0\.0 and speaks protocol 5\.0, newer than this Floti desktop \(4\.1\).*Update the Floti desktop app on this computer\.$/)
  })

  it('restarts nothing when the floti could not be run, or its version line does not read', () => {
    expect(hostUpdatePlan(older, { path, versionLine: null }, ours)).toEqual({
      kind: 'cannot',
      sentence: `Floti did not restart the host on this computer: the floti at ${path} could not be run to say which protocol it speaks.`
    })
    expect(hostUpdatePlan(older, { path, versionLine: 'floti 2.4.1' }, ours)).toEqual({
      kind: 'cannot',
      sentence: `Floti did not restart the host on this computer: the floti at ${path} did not say which protocol it speaks.`
    })
  })

  describe('a host that welcomed this Floti', () => {
    const restartable = { kind: 'restart', to: '3.2.0-preview.4' } as const
    const older = { remote: false, hostVersion: '3.2.0-preview.3', desktopVersion: '3.2.0-preview.4', keeperLink: 1 }
    const offered = 'You can restart the host from Settings › Hosts.'

    it('asks for the floti a restart starts, then the host’s keeper, then restarts an older host whose keeper that floti takes back', () => {
      expect(welcomedHostUpdatePlan(older)).toEqual({ kind: 'askTarget' })
      expect(welcomedHostUpdatePlan({ ...older, target: restartable })).toEqual({ kind: 'askHost', to: '3.2.0-preview.4' })
      expect(welcomedHostUpdatePlan({ ...older, target: restartable, host: { keeperLink: 1 } })).toEqual({
        kind: 'restart',
        to: '3.2.0-preview.4'
      })
    })

    it('keeps an older host running when its keeper speaks another link, or it runs none: its sessions and terminals would end', () => {
      expect(welcomedHostUpdatePlan({ ...older, target: restartable, host: { keeperLink: 2 } })).toEqual({
        kind: 'keep',
        why: `Floti did not restart the host on this computer from 3.2.0-preview.3 to 3.2.0-preview.4: its session keeper speaks link 2 and floti 3.2.0-preview.4 takes back link 1, so its sessions and terminals would end. ${offered}`
      })
      expect(welcomedHostUpdatePlan({ ...older, target: restartable, host: { keeperLink: null } })).toEqual({
        kind: 'keep',
        why: `Floti did not restart the host on this computer from 3.2.0-preview.3 to 3.2.0-preview.4: the host runs no session keeper, so its sessions and terminals would end. ${offered}`
      })
    })

    it('keeps a host the same as or newer than this Floti, asking nothing', () => {
      expect(welcomedHostUpdatePlan({ ...older, hostVersion: '3.2.0-preview.4' })).toEqual({ kind: 'keep', why: null })
      expect(welcomedHostUpdatePlan({ ...older, hostVersion: '3.2.0' })).toEqual({ kind: 'keep', why: null })
      expect(welcomedHostUpdatePlan({ ...older, hostVersion: 'not a version' })).toEqual({ kind: 'keep', why: null })
    })

    it('keeps a host on another computer, asking nothing', () => {
      expect(welcomedHostUpdatePlan({ ...older, remote: true, target: restartable, host: { keeperLink: 1 } })).toEqual({
        kind: 'keep',
        why: null
      })
    })

    it('keeps an older host when the floti a restart starts cannot serve this Floti, or is another release whose keeper link is not known', () => {
      const cannot = { kind: 'cannot', sentence: 'Floti did not restart this PC’s host: the floti at x could not be run to say which protocol it speaks.' } as const
      expect(welcomedHostUpdatePlan({ ...older, target: cannot })).toEqual({ kind: 'keep', why: cannot.sentence })
      for (const to of ['3.2.0-preview.3', '3.2.0-preview.5']) {
        expect(welcomedHostUpdatePlan({ ...older, target: { kind: 'restart', to }, host: { keeperLink: 1 } })).toEqual({
          kind: 'keep',
          why: `Floti did not restart the host on this computer from 3.2.0-preview.3 to ${to}: that floti is not this Floti’s own 3.2.0-preview.4, so whether it takes the host’s sessions and terminals over is not known. ${offered}`
        })
      }
    })
  })

  it('never restarts a host the refusal says is newer than this Floti', () => {
    const newer = { host: { major: 4, minor: 3 }, client: ours, update: 'client' as const }
    const plan = hostUpdatePlan(newer, { path, versionLine: 'floti 3.0.0 protocol 4.1 windows x64' }, ours)
    expect(plan).toEqual({
      kind: 'cannot',
      sentence: 'The host on this computer speaks protocol 4.3, newer than this Floti desktop (4.1), so restarting it would not help. Update the Floti desktop app on this computer.'
    })
  })
})
