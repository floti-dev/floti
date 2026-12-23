require 'json'

package = JSON.parse(File.read(File.join(__dir__, '..', 'package.json')))
app = JSON.parse(File.read(File.join(__dir__, '..', '..', '..', 'app.json')))['expo']

Pod::Spec.new do |s|
  s.name = 'FlotiPush'
  s.version = package['version']
  s.summary = package['description']
  s.homepage = 'https://floti.dev'
  s.license = package['license']
  s.author = 'Floti'
  s.source = { git: 'https://github.com/floti-dev/floti.git' }
  s.platforms = { ios: app['ios']['deploymentTarget'] }
  s.swift_version = '5.9'
  s.static_framework = true
  # scripts/build-core.mjs puts the core's C headers in `core`.
  s.source_files = '*.swift', 'Shared/*.swift', 'core/*.h'
  s.resources = 'Shared/*.png'
  s.exclude_files = 'Package.swift'
  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES' }
  s.dependency 'ExpoModulesCore'
  s.dependency 'FlotiMobileCore'
end
