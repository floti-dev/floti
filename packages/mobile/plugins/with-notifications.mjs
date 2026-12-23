import { readdirSync } from 'node:fs'
import { join } from 'node:path'
import { withXcodeProject } from 'expo/config-plugins'

const NAME = 'FlotiNotifications'
const SHARED = 'modules/push/ios/Shared'

/**
 * Adds the extension that opens a notification before iOS shows it: the Swift
 * in `targets/notifications` with what it shares with the push module, and
 * `crates/push-open` as `scripts/build-core.mjs` leaves it in
 * `targets/notifications/lib`. It links no pod.
 */
export default function withNotifications(config) {
  return withXcodeProject(config, (xcode) => {
    const project = xcode.modResults
    if (project.pbxTargetByName(NAME) ?? project.pbxTargetByName(`"${NAME}"`)) return xcode
    const { projectRoot } = xcode.modRequest
    const shared = readdirSync(join(projectRoot, SHARED)).sort()
    // From `ios`, where the project is.
    const every = (kind) => shared.filter((name) => name.endsWith(kind)).map((name) => `../${SHARED}/${name}`)
    const sources = ['../targets/notifications/NotificationService.swift', ...every('.swift')]
    const resources = ['../targets/notifications/PrivacyInfo.xcprivacy', ...every('.png')]

    // The library takes these two to be there, and makes no dependency without them.
    const { objects } = project.hash.project
    objects.PBXTargetDependency ??= {}
    objects.PBXContainerItemProxy ??= {}
    const target = project.addTarget(NAME, 'app_extension', NAME, `${config.ios.bundleIdentifier}.notifications`)
    project.addBuildPhase(sources, 'PBXSourcesBuildPhase', 'Sources', target.uuid)
    project.addBuildPhase(resources, 'PBXResourcesBuildPhase', 'Resources', target.uuid)
    project.addBuildPhase([], 'PBXFrameworksBuildPhase', 'Frameworks', target.uuid)
    const group = project.addPbxGroup([...sources, ...resources], NAME, '"."')
    project.addToPbxGroup(group.uuid, project.getFirstProject().firstProject.mainGroup)

    const configurations = project.pbxXCBuildConfigurationSection()
    const list = project.pbxXCConfigurationList()[target.pbxNativeTarget.buildConfigurationList]
    for (const { value } of list.buildConfigurations) {
      Object.assign(configurations[value].buildSettings, {
        APPLICATION_EXTENSION_API_ONLY: 'YES',
        CODE_SIGN_ENTITLEMENTS: '"../targets/notifications/notifications.entitlements"',
        CODE_SIGN_STYLE: 'Automatic',
        // The app's, which signs it with the same team.
        ...(config.ios.appleTeamId && { DEVELOPMENT_TEAM: config.ios.appleTeamId }),
        CURRENT_PROJECT_VERSION: `"${config.ios.buildNumber ?? '1'}"`,
        INFOPLIST_FILE: '"../targets/notifications/Info.plist"',
        IPHONEOS_DEPLOYMENT_TARGET: `"${config.ios.deploymentTarget}"`,
        // A list, as React Native's pod step appends to it, and to the very text of one that is not.
        LIBRARY_SEARCH_PATHS: ['"$(inherited)"', '"$(SRCROOT)/../targets/notifications/lib/$(PLATFORM_NAME)"'],
        MARKETING_VERSION: `"${config.version}"`,
        OTHER_LDFLAGS: '"-lfloti_push_open"',
        SWIFT_OBJC_BRIDGING_HEADER: '"../modules/push/ios/core/floti_push_open.h"',
        SWIFT_VERSION: '5.0',
        TARGETED_DEVICE_FAMILY: '"1"'
      })
    }
    return xcode
  })
}
