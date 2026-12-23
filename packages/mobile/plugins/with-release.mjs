/** Takes the build number and the Apple team of an app to upload from `scripts/ios-release.mjs`. */
export default function withRelease(config) {
  const { FLOTI_BUILD_NUMBER: buildNumber, FLOTI_APPLE_TEAM: appleTeamId } = process.env
  if (buildNumber) config.ios.buildNumber = buildNumber
  if (appleTeamId) config.ios.appleTeamId = appleTeamId
  return config
}
