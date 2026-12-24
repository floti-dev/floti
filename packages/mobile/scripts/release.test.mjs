import { expect, test } from 'vitest'
import { buildNumberAt, certificateOf, commitOf, teamIdOf, versionOf } from './release.mjs'

test('a build number grows with the time, in parts of plain numbers', () => {
  const times = ['2026-12-09T23:59:00Z', '2026-12-10T00:00:00Z', '2026-12-10T09:05:00Z', '2026-12-10T10:00:00Z', '2027-01-01T00:07:00Z']
  const numbers = times.map((time) => buildNumberAt(new Date(time)))
  expect(numbers).toEqual(['20261209.2359', '20261210.0', '20261210.905', '20261210.1000', '20270101.7'])
})

test('a team is ten letters and digits', () => {
  expect(teamIdOf(' ab12cd34ef\n')).toBe('AB12CD34EF')
  expect(teamIdOf('Somebody Inc.')).toBeNull()
  expect(teamIdOf('')).toBeNull()
})

test('an APK has one certificate, and not the debug key’s', () => {
  const signer = (number, digest) =>
    `Signer #${number} certificate DN: CN=Floti\nSigner #${number} certificate SHA-256 digest: ${digest}\nSigner #${number} certificate SHA-1 digest: ${'0'.repeat(40)}\n`
  const own = 'ab'.repeat(32)
  expect(certificateOf(signer(1, own))).toBe(own)
  expect(() => certificateOf(signer(1, 'fac61745dc0903786fb9ede62a962b399f7348f0bb6f899b8332667591033b9c'))).toThrow('debug key')
  expect(() => certificateOf(signer(1, own) + signer(2, 'cd'.repeat(32)))).toThrow('2 signing certificates')
  expect(() => certificateOf('')).toThrow('0 signing certificates')
})

test('an APK’s version is three numbers, of this app', () => {
  const badging = (name, version) => `package: name='${name}' versionCode='48' versionName='${version}' platformBuildVersionName='17'\n`
  expect(versionOf(badging('dev.floti.mobile', '0.1.0'))).toBe('0.1.0')
  expect(() => versionOf(badging('dev.floti.mobile', '0.1.0 beta'))).toThrow('three numbers')
  expect(() => versionOf(badging('dev.example.app', '0.1.0'))).toThrow('dev.example.app')
  expect(() => versionOf('')).toThrow('no app')
})

test('a run’s APK may be published where the run is of main and its APK job passed', () => {
  const run = {
    path: '.github/workflows/mobile.yml',
    head_branch: 'main',
    event: 'push',
    head_sha: 'c0ffee',
    conclusion: 'cancelled',
    head_repository: { full_name: 'example/floti' }
  }
  const jobs = [
    { name: 'app (iPhone simulator)', conclusion: 'cancelled' },
    { name: 'APK (Android)', conclusion: 'success' }
  ]
  const commit = (changes, itsJobs = jobs) => commitOf({ ...run, ...changes }, itsJobs, 'example/floti')
  expect(commit({})).toBe('c0ffee')
  expect(commit({ event: 'workflow_dispatch' })).toBe('c0ffee')
  expect(() => commit({ path: '.github/workflows/host.yml' })).toThrow('Mobile workflow')
  expect(() => commit({ head_repository: { full_name: 'fork/floti' } })).toThrow('another repository')
  expect(() => commit({ head_branch: 'agent/x' })).toThrow('not on main')
  expect(() => commit({ event: 'pull_request' })).toThrow('pull_request')
  expect(() => commit({}, [{ name: 'APK (Android)', conclusion: 'failure' }])).toThrow('failure')
  expect(() => commit({}, [{ name: 'APK (Android)', conclusion: null }])).toThrow('nothing yet')
})
