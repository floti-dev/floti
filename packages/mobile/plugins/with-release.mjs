import { withAppBuildGradle } from 'expo/config-plugins'

/** The highest version code Android takes. */
const HIGHEST_VERSION_CODE = 2_100_000_000

const CONFIGS = '    signingConfigs {\n'

/** Gradle reads the environment itself, so neither value is written into the project. */
const RELEASE_CONFIG = `        release {
            def flotiKeystore = System.getenv('FLOTI_ANDROID_KEYSTORE')
            def flotiPassword = System.getenv('FLOTI_ANDROID_KEYSTORE_PASSWORD')
            if (!flotiKeystore != !flotiPassword) {
                throw new GradleException('Set both FLOTI_ANDROID_KEYSTORE and FLOTI_ANDROID_KEYSTORE_PASSWORD, or neither')
            }
            if (flotiKeystore) {
                storeFile file(flotiKeystore)
                storeType 'PKCS12'
                storePassword flotiPassword
                keyAlias 'floti'
                keyPassword flotiPassword
            }
        }
`

/** The release build type, up to the key the template signs it with. */
const TEMPLATE_KEY = /(\n {8}release \{\n(?: {12}\/\/.*\n)* {12}signingConfig )signingConfigs\.debug\n/

const KEY = "System.getenv('FLOTI_ANDROID_KEYSTORE') ? signingConfigs.release : signingConfigs.debug\n"

/** `android/app/build.gradle` with a release signed by the keystore the environment names, or by the debug key where it names none. */
export function signRelease(contents) {
  if (contents.includes(RELEASE_CONFIG)) return contents
  if (!contents.includes(CONFIGS) || !TEMPLATE_KEY.test(contents)) {
    throw new Error('android/app/build.gradle does not sign a release as this plugin knows it')
  }
  return contents
    .replace(TEMPLATE_KEY, (_, start) => start + KEY)
    .replace(CONFIGS, () => CONFIGS + RELEASE_CONFIG)
}

function versionCodeOf(text) {
  const code = Number(text)
  if (!/^[1-9]\d*$/.test(text) || code > HIGHEST_VERSION_CODE) {
    throw new Error(`FLOTI_VERSION_CODE is a whole number from 1 to ${HIGHEST_VERSION_CODE}, not "${text}"`)
  }
  return code
}

/**
 * Takes what only a release has from the environment: the build number and the
 * Apple team from `scripts/ios-release.mjs`, Android's version code from CI,
 * and, when Gradle runs, the keystore that signs the APK.
 */
export default function withRelease(config) {
  const { FLOTI_BUILD_NUMBER: buildNumber, FLOTI_APPLE_TEAM: appleTeamId, FLOTI_VERSION_CODE: versionCode } = process.env
  if (buildNumber) config.ios.buildNumber = buildNumber
  if (appleTeamId) config.ios.appleTeamId = appleTeamId
  if (versionCode) config.android.versionCode = versionCodeOf(versionCode)
  return withAppBuildGradle(config, (gradle) => {
    gradle.modResults.contents = signRelease(gradle.modResults.contents)
    return gradle
  })
}
