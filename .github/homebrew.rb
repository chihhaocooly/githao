require "digest"

tag = ARGV.fetch(0)
abort "版本格式須為 vX.Y.Z" unless tag.match?(/\Av\d+\.\d+\.\d+\z/)
version = tag.delete_prefix("v")
base = "https://github.com/chihhaocooly/githao/releases/download/#{tag}"

# 直接從公開的壓縮檔計算校驗碼，避免重跑工作流程時使用另一份建置結果。
def checksum(name)
  Digest::SHA256.file("dist/#{name}").hexdigest
end

mac_arm = "githao-#{tag}-macos-arm64.zip"
mac_intel = "githao-#{tag}-macos-x86_64.zip"
linux_arm = "githao-#{tag}-linux-arm64.tar.gz"
linux_intel = "githao-#{tag}-linux-x86_64.tar.gz"

puts <<~FORMULA
  class Githao < Formula
    desc "Interactive Git history and branch graph for the terminal"
    homepage "https://github.com/chihhaocooly/githao"
    version "#{version}"

    on_macos do
      on_arm do
        url "#{base}/#{mac_arm}"
        sha256 "#{checksum(mac_arm)}"
      end

      on_intel do
        url "#{base}/#{mac_intel}"
        sha256 "#{checksum(mac_intel)}"
      end
    end

    on_linux do
      on_arm do
        url "#{base}/#{linux_arm}"
        sha256 "#{checksum(linux_arm)}"
      end

      on_intel do
        url "#{base}/#{linux_intel}"
        sha256 "#{checksum(linux_intel)}"
      end
    end

    def install
      bin.install "githao"
    end

    test do
      assert_equal "githao \#{version}", shell_output("\#{bin}/githao --version").strip
      assert_match "[main]", shell_output("\#{bin}/githao --demo --print")
    end
  end
FORMULA
