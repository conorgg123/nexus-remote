class NexusRemoteHost < Formula
  desc "Secure Nexus Remote host daemon"
  homepage "https://github.com/conorgg123/nexus-remote"
  url "https://github.com/conorgg123/nexus-remote/releases/download/v0.1.0/nexus-host-macos-universal-0.1.0.tar.gz"
  sha256 "TO_BE_FILLED_BY_RELEASE"
  license "MIT"

  def install
    bin.install "nexus-host-daemon"
  end

  service do
    run [opt_bin/"nexus-host-daemon"]
    keep_alive true
    log_path var/"log/nexus-host-daemon.log"
    error_log_path var/"log/nexus-host-daemon.err.log"
  end
end
