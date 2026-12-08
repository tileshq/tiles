class Tiles < Formula
  desc "Charts and dashboards in your terminal, drawn by your AI coding tool"
  homepage "https://github.com/tileshq/tiles"
  # Formulae cannot put `url` inside `on_arm` / `on_intel`, so pick the
  # release tarball for this Mac's architecture here.
  if Hardware::CPU.arm?
    url "https://github.com/tileshq/tiles/releases/download/v0.3.0/tiles-v0.3.0-aarch64-apple-darwin.tar.gz"
    sha256 "1a16da185035491f26869898eff2e9efc7d659c7ae975e4099d03ac08875c542"
  else
    url "https://github.com/tileshq/tiles/releases/download/v0.3.0/tiles-v0.3.0-x86_64-apple-darwin.tar.gz"
    sha256 "03e5e19b56eca007cf590d711c9a580383e5dc13e1935ee5998ebfd854c4ba2e"
  end
  license "FSL-1.1-ALv2"

  # Release builds pin prebuilt macOS bottles here from signed SHA256SUMS so
  # installs pour a bottle without requiring up-to-date Command Line Tools.
  # The release tarballs above are used only when no bottle tag matches or with
  # --build-from-source.
  bottle do
    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"
  end

  depends_on :macos

  def install
    bin.install "tiles"
  end

  def caveats
    <<~EOS
      Next, run `tiles setup`. It finds the coding tools on your PATH
      and asks once before it changes anything.
    EOS
  end

  test do
    assert_match "0.3.0", shell_output("#{bin}/tiles --version")
  end
end
