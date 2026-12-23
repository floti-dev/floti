require 'json'

package = JSON.parse(File.read(File.join(__dir__, '..', 'package.json')))
app = JSON.parse(File.read(File.join(__dir__, '..', '..', '..', 'app.json')))['expo']

# Only packages the Rust library: nothing here is compiled. The library is a
# dynamic framework that CocoaPods embeds and signs with the app, and
# @ubjs/react-native, the app's own dependency, opens it by name.
Pod::Spec.new do |s|
  s.name = 'FlotiMobileCore'
  s.version = package['version']
  s.summary = package['description']
  s.homepage = 'https://floti.dev'
  s.license = package['license']
  s.author = 'Floti'
  s.source = { git: package['repository']['url'] }
  s.platforms = { ios: app['ios']['deploymentTarget'] }
  s.vendored_frameworks = 'floti_mobile_core.xcframework'
  s.dependency 'UbjsReactNative'
end
