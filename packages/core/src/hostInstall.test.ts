import { describe, expect, it } from 'vitest'
import {
  compareVersions,
  describeInstallFailure,
  describeUnsettledUpdate,
  UPDATE_UP_TO_DATE_EXIT,
  FLOTI_UPDATE_SINCE,
  hasFlotiUpdate,
  hostFlotiOlder,
  hostUpdatePlan,
  welcomedHostUpdatePlan,
  flotiStatus,
  flotiUpdateWorkingLine,
  parseProtocol,
  installCommand,
  isPreview,
  parseStandaloneProbe,
  standaloneProbeLine,
  judgeProtocol,
  localHostVersions,
  localHostVersionsSentence,
  parseShortVersion,
  parseSystemLine,
  parseVersionLine,
  restartHostConfirmTone,
  restartHostDetail,
  restartHostQuestion,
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
    expect(parseSystemLine('Linux x86_64\n')).toEqual({ os: 'linux', cpu: 'x64', label: 'Linux x86_64' })
    expect(parseSystemLine('Darwin arm64')).toEqual({ os: 'macos', cpu: 'arm64', label: 'macOS arm64' })
    expect(parseSystemLine('Linux aarch64')).toEqual({ os: 'linux', cpu: 'arm64', label: 'Linux aarch64' })
    expect(parseSystemLine('Windows_NT AMD64\r\n')).toEqual({ os: 'windows', cpu: 'x64', label: 'Windows AMD64' })
    expect(parseSystemLine('MINGW64_NT-10.0-26100 x86_64')?.os).toBe('windows')
    expect(parseSystemLine('FreeBSD arm64')).toEqual({ os: null, cpu: 'arm64', label: 'FreeBSD arm64' })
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
    // PowerShell's, 5.1's and 7's.
    expect(saysNotFound(1, "floti : The term 'floti' is not recognized as the name of a cmdlet, function,")).toBe(true)
    expect(saysNotFound(1, "floti: The term 'floti' is not recognized as a name of a cmdlet, function,")).toBe(true)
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

describe('the lines sent to a computer', () => {
  it('looks for floti where the install scripts put it, for a login whose PATH has no such folder', () => {
    expect(standaloneProbeLine('macos')).toBe('echo "$HOME/.local/bin/floti" && "$HOME/.local/bin/floti" version')
    expect(standaloneProbeLine('linux')).toBe(standaloneProbeLine('macos'))
    // On Windows a line any login's shell passes on.
    expect(standaloneProbeLine('windows')).toMatch(/^powershell .* -EncodedCommand [A-Za-z0-9+/=]+$/)
    expect(parseStandaloneProbe('/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n')).toEqual({
      path: '/Users/me/.local/bin/floti',
      found: { version: '3.0.0', protocol: '3.0', protocolNumbers: { major: 3, minor: 0 }, os: 'macos', cpu: 'arm64' }
    })
    // Windows ends its lines with a CR.
    expect(
      parseStandaloneProbe('C:\\Users\\me\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe \r\nfloti 3.0.0 protocol 3.0 windows x64\r\n')
        ?.path
    ).toBe('C:\\Users\\me\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe')
    // Only the path, as when nothing is there; or a login's own line first.
    expect(parseStandaloneProbe('/Users/me/.local/bin/floti\n')).toBeNull()
    expect(parseStandaloneProbe('Welcome!\n/Users/me/.local/bin/floti\nfloti 3.0.0 protocol 3.0 macos arm64\n')).toBeNull()
  })

  it('reads the status floti ended with from its words where a PowerShell login gives 1', () => {
    const said = (code: number, stdout: string, stderr = ''): number | null => flotiStatus({ code, stdout, stderr })
    expect(said(1, '', 'floti update-stop: no host is running on this computer.\r\n')).toBe(3)
    expect(said(1, '', 'usage: floti host\n')).toBe(2)
    expect(said(1, 'floti 3.0.0 is up to date on stable (its newest is 3.0.0).\n')).toBe(4)
    expect(said(0, 'The Floti host starts at the next sign-in.\n')).toBe(10)
    expect(said(1, '', 'floti update: no network.\n')).toBe(1)
    expect(said(7, 'usage: floti host\n')).toBe(7)
  })

  it('tells a preview, which floti.dev’s install scripts never reach, from a stable release', () => {
    expect(isPreview('3.2.0-preview.3')).toBe(true)
    expect(isPreview('3.2.0')).toBe(false)
    expect(installCommand('macos')).toBe(installCommand('linux'))
  })

  it('S15: names the step that failed, and says a floti that was there still works', () => {
    expect(describeInstallFailure('install', 'build-box')).toEqual({
      title: 'Couldn’t install on build-box',
      fix: 'Run the install command from floti.dev on build-box to see why.'
    })
    expect(describeInstallFailure('stop', 'build-box').fix).toBe(
      'Try again, or run floti update-stop --stop on build-box.'
    )
    expect(describeInstallFailure('update', 'build-box')).toEqual({
      title: 'The host update failed on build-box',
      fix: 'Run floti update in a terminal on build-box to see why.'
    })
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
      title: 'Host on build-box is up to date',
      fix: 'Nothing newer is on its channel.'
    })
    expect(describeUnsettledUpdate('stoppedWaiting', 'build-box').title).toBe(
      'Stopped waiting for build-box'
    )
    expect(describeUnsettledUpdate('stoppedWaiting', 'build-box').fix).toContain('It may still be running there.')
    expect(describeUnsettledUpdate('unconfirmed', 'build-box').title).toBe(
      'Couldn’t confirm the update on build-box'
    )
  })

  it('starts a floti update with the floti it replaces', () => {
    const offer: InstallOffer = {
      system: { os: 'linux', cpu: 'x64', label: 'Linux x86_64' },
      found: { version: '2.5.0', protocol: '3.1' },
      action: 'update',
      how: 'flotiUpdate',
      sessions: null,
      talks: true
    }
    expect(flotiUpdateWorkingLine('build-box', offer)).toBe('Updating the host on build-box from 2.5.0…')
  })
})

describe('S16: the floti a host keeps by its full path', () => {
  it('starts every line with it, quoted as the bridge quotes it', () => {
    expect(flotiLine(undefined, 'version')).toBe('floti version')
    expect(flotiLine('/home/me/.local/bin/floti', 'setup')).toBe('/home/me/.local/bin/floti setup')
    // PowerShell reads a quoted path as text: a Windows path goes unquoted,
    // and one that must be quoted goes through cmd.
    expect(flotiLine('C:\\Users\\me\\floti.exe', 'connect --host-key')).toBe('C:/Users/me/floti.exe connect --host-key')
    expect(flotiLine('C:\\Users\\Me Too\\floti.exe', 'version')).toBe('cmd /c call "C:\\Users\\Me Too\\floti.exe" version')
    expect(flotiLine('C:\\Users\\Me&You\\floti.exe', 'version')).toBe('cmd /c call "C:\\Users\\Me&You\\floti.exe" version')
    expect(flotiLine('/home/me too/floti', 'version')).toBe('"/home/me too/floti" version')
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
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update this PC’s host to 2.4.1?')
    expect(restartHostDetail(offer)).toBeNull()
  })

  it('S13: one whose keeper the carried floti cannot speak to names how many sessions end', () => {
    const offer = { hostVersion: '2.4.0', sessions: 2, ends: 2 }
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update this PC’s host to 2.4.1 and end 2 sessions?')
    expect(restartHostQuestion({ ...offer, sessions: 1, ends: 1 }, '2.4.1')).toBe(
      'Update this PC’s host to 2.4.1 and end 1 session?'
    )
    expect(restartHostDetail(offer)).toBe('Version 2.4.0 cannot keep these sessions running.')
  })

  it('S15 and S16: a protocol-1.x host is asked as ending no session, and says every session and terminal keeps running', () => {
    const offer = { hostVersion: 'protocol 1.4', sessions: null, ends: 0 }
    expect(restartHostQuestion(offer, '2.4.1')).toBe('Update this PC’s host to 2.4.1?')
    expect(restartHostDetail(offer)).toBe('Any session or terminal the new host cannot take over ends.')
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
      'This PC’s host is 2.4.0. Restart it to update to 2.4.1.'
    )
  })

  it('S8: a Floti behind its host is told to update Floti on this PC', () => {
    expect(localHostVersionsSentence({ older: 'desktop', host: 'protocol 2.2', desktop: 'protocol 2.0' })).toBe(
      'This PC’s host is protocol 2.2, newer than this Floti desktop (protocol 2.0), so Floti cannot connect. Update Floti desktop.'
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
      'This PC’s host is protocol 1.4. Restart it to update to protocol 2.0.'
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
        'Floti did not restart this PC’s host: /opt/floti tools/floti is 2.4.1-preview.11, older than this Floti desktop. Update it there.'
    })
  })

  it('restarts nothing onto a floti too far ahead, and says to update Floti', () => {
    const plan = hostUpdatePlan(older, { path, versionLine: 'floti 4.0.0 protocol 5.0 windows x64' }, ours)
    expect(plan.kind).toBe('cannot')
    expect(plan.kind === 'cannot' && plan.sentence).toMatch(/is 4\.0\.0, newer than this Floti desktop\. Update Floti desktop\.$/)
  })

  it('restarts nothing when the floti could not be run, or its version line does not read', () => {
    expect(hostUpdatePlan(older, { path, versionLine: null }, ours)).toEqual({
      kind: 'cannot',
      sentence: `Floti did not restart this PC’s host, because it could not read the version of ${path}.`
    })
    expect(hostUpdatePlan(older, { path, versionLine: 'floti 2.4.1' }, ours)).toEqual({
      kind: 'cannot',
      sentence: `Floti did not restart this PC’s host, because it could not read the version of ${path}.`
    })
  })

  describe('a host that welcomed this Floti', () => {
    const restartable = { kind: 'restart', to: '3.2.0-preview.4' } as const
    const older = { remote: false, hostVersion: '3.2.0-preview.3', desktopVersion: '3.2.0-preview.4', keeperLink: 1 }
    const offered = 'You can restart the host in Computers & phones.'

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
      sentence: 'This PC’s host is newer than this Floti desktop. Update Floti desktop.'
    })
  })
})
