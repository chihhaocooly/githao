require "digest"

tag = ARGV.fetch(0)
abort "版本格式須為 vX.Y.Z" unless tag.match?(/\Av\d+\.\d+\.\d+\z/)
version = tag.delete_prefix("v")
base = "https://github.com/chihhaocooly/githao/releases/download/#{tag}"

# 直接從公開的壓縮檔計算校驗碼，避免重跑工作流程時使用另一份建置結果。
def archive(tag, arch)
  name = "githao-#{tag}-macos-#{arch}.zip"
  [name, Digest::SHA256.file("dist/#{name}").hexdigest]
end

arm_name, arm_sha = archive(tag, "arm64")
intel_name, intel_sha = archive(tag, "x86_64")

puts <<~FORMULA
  class Githao < Formula
    desc "Interactive Git history and branch graph for the terminal"
    homepage "https://github.com/chihhaocooly/githao"
    version "#{version}"

    on_arm do
      url "#{base}/#{arm_name}"
      sha256 "#{arm_sha}"
    end

    on_intel do
      url "#{base}/#{intel_name}"
      sha256 "#{intel_sha}"
    end

    depends_on :macos

    def install
      bin.install "githao"
    end

    test do
      assert_equal "githao \#{version}", shell_output("\#{bin}/githao --version").strip
      assert_match "[main]", shell_output("\#{bin}/githao --demo --print")
    end
  end
FORMULA
