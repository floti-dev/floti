import { afterEach, expect, test, vi } from 'vitest'
import withRelease, { signRelease } from './with-release.mjs'

const TEMPLATE = `android {
    signingConfigs {
        debug {
            storeFile file('debug.keystore')
        }
    }
    buildTypes {
        debug {
            signingConfig signingConfigs.debug
        }
        release {
            // Caution! In production, you need to generate your own keystore file.
            signingConfig signingConfigs.debug
            minifyEnabled true
        }
    }
}
`

afterEach(() => vi.unstubAllEnvs())

test('a release takes the keystore of the environment, and a debug build keeps the debug key', () => {
  const signed = signRelease(TEMPLATE)
  const [debug, release] = signed.slice(signed.indexOf('buildTypes')).split('        release {')
  expect(debug).toContain('signingConfig signingConfigs.debug\n')
  expect(release).toContain("signingConfig System.getenv('FLOTI_ANDROID_KEYSTORE') ? signingConfigs.release : signingConfigs.debug\n")
  expect(signed).toContain("keyAlias 'floti'")
  expect(signRelease(signed)).toBe(signed)
})

test('neither the keystore nor its password is written into the project', () => {
  vi.stubEnv('FLOTI_ANDROID_KEYSTORE', '/tmp/made-up.p12')
  vi.stubEnv('FLOTI_ANDROID_KEYSTORE_PASSWORD', 'made-up-password')
  expect(signRelease(TEMPLATE)).not.toContain('made-up')
})

test.each([
  ['no signing configs', TEMPLATE.replace('signingConfigs {', 'signing {')],
  ['another key on the release', TEMPLATE.replace(/signingConfigs\.debug(?=\n {12}minify)/, 'signingConfigs.other')]
])('a template with %s is refused', (_, contents) => {
  expect(() => signRelease(contents)).toThrow('does not sign a release')
})

test('the version code comes from the environment, and only a number Android takes', () => {
  const versionCode = () => withRelease({ name: 'Floti', slug: 'floti', ios: {}, android: {} }).android.versionCode
  vi.stubEnv('FLOTI_VERSION_CODE', '')
  expect(versionCode()).toBeUndefined()
  vi.stubEnv('FLOTI_VERSION_CODE', '48')
  expect(versionCode()).toBe(48)
  for (const wrong of ['0', '4.8', 'next', '2100000001']) {
    vi.stubEnv('FLOTI_VERSION_CODE', wrong)
    expect(versionCode).toThrow('FLOTI_VERSION_CODE')
  }
})
