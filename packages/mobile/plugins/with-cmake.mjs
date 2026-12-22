import { withProjectBuildGradle } from 'expo/config-plugins'

/**
 * Builds every native module with a CMake whose ninja handles paths longer
 * than Windows' 260 characters. The one Gradle takes by default does not, and
 * a checkout a few folders deep already passes that inside node_modules.
 */
const CMAKE = '3.31.6'

const BLOCK = `
subprojects {
  plugins.withId('com.android.base') {
    android.externalNativeBuild.cmake.version = '${CMAKE}'
  }
}
`

export default function withCmake(config) {
  return withProjectBuildGradle(config, (gradle) => {
    if (!gradle.modResults.contents.includes(BLOCK)) gradle.modResults.contents += BLOCK
    return gradle
  })
}
