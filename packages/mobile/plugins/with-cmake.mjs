import { withProjectBuildGradle } from 'expo/config-plugins'

/**
 * Builds every native module with a CMake whose ninja handles paths longer
 * than Windows' 260 characters. The one Gradle takes by default does not, and
 * a checkout a few folders deep already passes that inside node_modules.
 */
const CMAKE = '3.31.6'

/** The line that configures the modules, after which it is too late. */
const CONFIGURES = 'apply plugin: "expo-root-project"'

const BLOCK = `subprojects {
  plugins.withId('com.android.base') {
    android.externalNativeBuild.cmake.version = '${CMAKE}'
  }
}

`

export default function withCmake(config) {
  return withProjectBuildGradle(config, (gradle) => {
    const { contents } = gradle.modResults
    if (contents.includes(BLOCK)) return gradle
    if (!contents.includes(CONFIGURES)) throw new Error(`android/build.gradle has no line ${CONFIGURES}`)
    gradle.modResults.contents = contents.replace(CONFIGURES, BLOCK + CONFIGURES)
    return gradle
  })
}
