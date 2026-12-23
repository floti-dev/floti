require 'json'

package = JSON.parse(File.read(File.join(__dir__, '..', 'package.json')))
app = JSON.parse(File.read(File.join(__dir__, '..', '..', '..', 'app.json')))['expo']

Pod::Spec.new do |s|
  s.name = 'FlotiPictures'
  s.version = package['version']
  s.summary = package['description']
  s.homepage = 'https://floti.dev'
  s.license = package['license']
  s.author = 'Floti'
  s.source = { git: 'https://github.com/floti-dev/floti.git' }
  s.platforms = { ios: app['ios']['deploymentTarget'] }
  s.swift_version = '5.9'
  s.static_framework = true
  s.source_files = '*.swift'
  s.exclude_files = 'Package.swift'
  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES' }
  s.dependency 'ExpoModulesCore'
end
