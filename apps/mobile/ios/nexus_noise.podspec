Pod::Spec.new do |s|
  s.name = 'nexus_noise'
  s.version = '0.1.0'
  s.summary = 'Nexus Noise XX FFI bridge'
  s.description = 'Rust-backed Noise XX transport bridge used by Nexus Remote mobile.'
  s.homepage = 'https://example.invalid/nexus-noise'
  s.source = { :path => '.' }
  s.license = { :type => 'MIT' }
  s.author = { 'Nexus Remote' => 'security@nexus.local' }
  s.platform = :ios, '13.0'
  s.vendored_frameworks = 'Frameworks/nexus_noise.framework'
end
