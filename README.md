# githao

用 Rust 撰寫的 Git 分支圖工具。在終端機就能查看彩色分支、篩選提交、閱讀差異，或用右鍵切換分支、合併、拉取與推送。分支線用 Unicode 字元繪製，顏色使用 ANSI，無須終端機圖片協定。

![githao 示範專案中，右鍵選單可切換到 feature/voice，或建立 voice 並追蹤 origin/voice](docs/terminal.png)

## 安裝

GitHao 的建置目標包含 Windows、macOS 與 Linux 的 ARM64、x86_64 架構。請先確認 `git --version` 可以執行。

> v0.1.3 及更早的版本只提供 macOS 預編譯檔。若 [最新版本](https://github.com/chihhaocooly/githao/releases/latest) 尚未列出你的平台，請先[從原始碼安裝](#從原始碼安裝)。

### Windows 免安裝版

先安裝 [Git for Windows](https://git-scm.com/install/windows)。在「設定 → 系統 → 關於」查看「系統類型」，從 [GitHub Releases](https://github.com/chihhaocooly/githao/releases/latest) 下載對應的 ZIP 和同一版的 `SHA256SUMS`，放進同一個空資料夾。

| 系統類型 | 壓縮檔結尾 |
| --- | --- |
| x64（Intel 或 AMD） | `-windows-x86_64.zip` |
| ARM64 | `-windows-arm64.zip` |

在該資料夾開啟 PowerShell，執行以下指令。校驗通過後會解壓縮並開啟示範專案。ZIP 內只有 `githao.exe`，不需要安裝 Rust。

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $zip = @(Get-ChildItem -File -Filter 'githao-*-windows-*.zip')
    if ($zip.Count -ne 1) { throw '請只放一份 Windows ZIP' }
    $hash = (Get-FileHash -LiteralPath $zip[0].FullName -Algorithm SHA256).Hash
    if ((Get-Content -LiteralPath .\SHA256SUMS) -notcontains "$hash  $($zip[0].Name)") {
        throw '校驗失敗，請確認 ZIP 和 SHA256SUMS 來自同一版本'
    }
    Expand-Archive -LiteralPath $zip[0].FullName -DestinationPath .\githao
    .\githao\githao.exe --demo --color
}
```

按 `q` 離開。把解壓後的 `githao` 資料夾移到固定位置，將該資料夾加入使用者環境變數 `Path`，重開終端機後就能在任何 Git 專案執行 `githao`。也可以直接指定執行檔與專案路徑，例如 `.\githao\githao.exe -C "C:\Projects\我的專案"`。若終端機攔截右鍵，按 `m` 即可開啟選單。

### Homebrew（macOS、Linux）

[Homebrew](https://brew.sh/zh-tw/) 會依作業系統和處理器選擇預編譯檔，不需要安裝 Rust。

```bash
brew install chihhaocooly/tap/githao
githao --demo --color
```

更新時執行 `brew update` 和 `brew upgrade chihhaocooly/tap/githao`。解除安裝用 `brew uninstall chihhaocooly/tap/githao`。

### 下載 macOS 或 Linux 預編譯檔

執行 `uname -m` 確認架構，從 [GitHub Releases](https://github.com/chihhaocooly/githao/releases/latest) 下載對應的壓縮檔和同一版的 `SHA256SUMS`，將兩個檔案放進空資料夾。

| 作業系統 | `uname -m` | 壓縮檔結尾 |
| --- | --- | --- |
| Linux | `x86_64` | `-linux-x86_64.tar.gz` |
| Linux | `aarch64` 或 `arm64` | `-linux-arm64.tar.gz` |
| macOS（Apple Silicon） | `arm64` | `-macos-arm64.zip` |
| macOS（Intel） | `x86_64` | `-macos-x86_64.zip` |

在該資料夾執行下列指令，先確認下載的檔名顯示 `OK`，再解壓縮並試跑。

**Linux** 預編譯檔採用靜態連結的 musl。以下指令使用 GNU `sha256sum`。

```bash
sha256sum --check --ignore-missing SHA256SUMS &&
  tar -xzf githao-*-linux-*.tar.gz &&
  ./githao --demo --color
```

**macOS** 預編譯檔未經 Apple Developer ID 簽署與公證。

```bash
shasum -a 256 --check --ignore-missing SHA256SUMS &&
  unzip githao-*-macos-*.zip &&
  ./githao --demo --color
```

### 從原始碼安裝

若要直接從 GitHub 編譯主分支，請先安裝支援 Rust 2024 edition 的工具鏈。Windows 使用 MSVC 工具鏈，需安裝 Visual Studio Build Tools 的「使用 C++ 的桌面開發」及對應架構的編譯工具。執行 `cargo install --git https://github.com/chihhaocooly/githao.git --locked githao`。若曾用其他方式安裝，請用 `type -a githao`（PowerShell 用 `Get-Command githao -All`）確認目前執行的是哪一份。

## 第一次使用

在終端機執行 `githao --demo --color`。示範模式會建立暫存 Git repo，包含 10 筆提交、兩個合併點、一個版本標籤和一份尚未提交的變更。示範用的 `origin` 也在本機暫存目錄內。`main` 領先 `origin/main` 一筆提交，可以離線試推。正常退出後會清除暫存目錄。

進入任何 Git 專案後執行 `githao`，或直接指定路徑。

```bash
githao -C /path/to/repo
githao --color -n 100
githao --print
```

- `--color` 讓這次互動介面強制顯示彩色，即使環境設有 `NO_COLOR`。一般情況可以省略。
- `--print` 輸出純文字圖。輸入或輸出連到管線時也會使用純文字模式。
- 預設載入 500 筆提交。右下角顯示 `+` 時可按 `l` 增加載入筆數，最多 100,000 筆。
- 提交時間依 Git 記錄的作者時區顯示，採用 24 小時制，例如 `2025-01-02 07:05`。
- 建議至少 80 欄、27 列。視窗縮窄時，提交時間、作者或提交碼會移到第二行。最小尺寸為 32 欄、10 列。

## 在父資料夾切換專案

假設 `~/Projects` 底下有 `githao/` 和 `nohaotype/` 兩個 Git 專案，直接在 `~/Projects` 執行 `githao`，或從其他目錄指定路徑。

```bash
githao -C ~/Projects
```

啟動時只掃描父資料夾的直屬子資料夾，依資料夾名稱排序，先顯示第一個可讀取的專案。若有多個專案，點左上角的專案名稱 `▾` 或按 `p` 開啟選單。`✓` 標示目前專案。點選另一個專案，或用 ↑、↓ 選取後按 `Enter`。按 `Esc` 或點選單外可取消，保留原本的差異畫面。

切換會重新讀取目標專案的分支、提交和未提交變更，清除搜尋與分支篩選，保留載入筆數和遠端顯示設定。切換檢視不會修改任何專案的檔案或分支。若啟動時已在 Git 工作目錄內，仍直接開啟該專案。從父資料夾使用 `--print` 或管線時，只輸出第一個可讀取專案的圖。

## 操作

| 按鍵 | 功能 |
| --- | --- |
| ↑、↓ 或 `k`、`j` | 移動選取列。展開時選擇檔案，開啟差異後捲動內容 |
| 左鍵或 `Enter` | 展開提交，再選檔案查看單檔差異。點同一筆提交可收合 |
| `d` | 查看整筆提交的訊息、檔案統計和所有差異 |
| ←、→ | 在差異畫面水平捲動 |
| `PgUp`、`PgDn`、`g`、`G` | 翻頁、最前、最後 |
| `/` | 搜尋已載入的摘要、作者、日期、時間、分支、標籤或提交碼 |
| `Enter`、`n`、`N` | 確認搜尋、下一筆、上一筆 |
| `p` 或點左上角的專案名稱 `▾` | 在父資料夾的多個 Git 專案之間切換 |
| `b`、`a` | 篩選分支、回到全部分支。只改變檢視範圍 |
| 右鍵或 `m` | 在提交列或 `b` 分支清單開啟選單。左鍵或 `Enter` 選擇操作，`Esc` 取消 |
| `R` | 顯示或隱藏本機已有的遠端追蹤分支，並回到全部分支 |
| `r` | 重新讀取專案，盡量保留目前選取的提交 |
| `Ctrl+L` | 重畫畫面並重新啟用滑鼠，保留目前檢視，不重讀 Git 資料 |
| `?` | 查看快捷鍵。視窗較小時用 ↑、↓ 或滾輪捲動 |
| `Esc`、`q` | 返回上一層，在主畫面離開。搜尋時按 `Esc` 恢復先前的搜尋字詞與位置 |
| `Ctrl+C` | 直接離開 |

切回內嵌終端機時，GitHao 收到焦點或視窗大小通知後會自動重畫。如果切換對話後畫面不完整或滑鼠沒有反應，先點一下終端機，再按 `Ctrl+L`。

## 查看單檔差異

執行 `githao --demo --color`，點一下分支圖上的 `v1.0`「合併旁白與字幕」。提交列下方會展開變更檔案，列出變更類型和增刪行數。寬視窗左側還會顯示提交碼、作者、提交時間和父提交。

點 `subtitles.txt`，終端機會上下分割。上半部保留分支圖、提交資訊和檔案清單，下半部以全寬顯示新增的「你好」和「Hello」。改點 `voice.toml`，下半部會切換成語速設定的差異，分隔線位置保持不變。滑鼠在上方檔案清單捲動可以切換檔案，在下方差異區捲動則可以閱讀上下文。

用鍵盤時，按 `Enter` 展開提交，以 ↑、↓ 選檔，再按 `Enter` 看差異。按一次 `Esc` 回到檔案清單，再按一次收合。也可以點各區右上角的 `×` 關閉。

## 切換分支

在 `main` 上對圖中的 `feature/voice` 分支標籤按右鍵，選「切換到 feature/voice」就會直接執行 `git switch`。也可以按 `b` 打開分支清單，選取分支後按 `m` 開啟相同的選單。選「只看」或直接在分支清單按 `Enter` 仍然只會篩選歷史。

切換後，右上角的分支名稱、空心圓與選取列會一起更新。若新的 HEAD 超出載入範圍，畫面會先篩選到該分支，按 `a` 可回到全部分支。

Git 會保留能帶過去的未提交變更。若切換會覆寫本機變更、分支正由其他工作樹使用，或有進行中的合併等操作，就會停止。

### 從遠端分支建立本機分支

在圖上或 `b` 分支清單中，對 `origin/feature/login` 按右鍵，選「建立並切換到 feature/login · 追蹤 origin/feature/login」。githao 會從選取的提交建立本機 `feature/login`，切換過去並將上游設為 `origin/feature/login`。若本機已有同名分支，選單會省略建立選項，原有提交和上游設定都會保留。

選單使用本機已有的遠端追蹤分支。若找不到分支，先確認 `R` 已開啟遠端顯示。若需要更新遠端資料，可在終端機執行 `git fetch origin`，再回到 githao 按 `r`。也可以在 `githao --demo --color` 裡對 `origin/voice` 試用，把本機 `voice` 設定為追蹤 `origin/voice`。

## 拉取與推送

切換到 `feature/login` 後，對圖上的本機 `feature/login` 標籤按右鍵。也可以按 `b` 選到目前所在的分支，再按 `m`。

![feature/login 的右鍵選單顯示 Pull 和 Push 的遠端目標](docs/sync.png)

- 選「Pull 從 origin/feature/login 拉取」會抓取上游更新，並在能快轉時更新本機分支。若歷史已分歧或會覆寫本機檔案，程式會停止並保留本機變更，不會自動建立合併提交或執行 rebase。
- 選「Push 推送到 origin/feature/login」後，核對來源、目標與提交碼，按 `y` 或點「確認推送」才會送出。按 `Esc` 或 `n` 取消。Push 只送出已提交的內容，不會強制推送。

只有目前所在、已設定遠端上游的本機分支會顯示這兩項操作。選單依實際上游顯示目標，即使按 `R` 隱藏遠端分支也能使用。若看不到選項，可用 `git branch -vv` 檢查追蹤設定。連線會沿用 Git 的憑證或 SSH 設定，請先在終端機完成需要互動輸入的登入步驟。

## 合併分支

假設右上角顯示 `○ main`，要把 `feature/login` 合併到 `main`，操作如下。

1. 在圖上對 `feature/login` 的分支標籤按右鍵。也可以按 `b` 開啟分支清單，選到 `feature/login` 後按 `m`。終端機若攔截右鍵，直接用 `m` 即可。
2. 選「合併 feature/login → main」。若多條分支指向同一筆提交，點標籤只會列出該分支的操作，點提交列其他位置則會列出該列所有分支。
3. 核對來源、目標與提交碼，點「確認合併」或按 `y` 才會執行。按 `Esc` 或 `n` 取消。

合併目標固定為目前所在的本機分支。來源可以是其他本機分支，或本機已有的遠端追蹤分支。篩選分支不會改變合併目標。HEAD 處於分離狀態時不提供合併。

合併前會重新核對兩端的分支與提交。若已追蹤的檔案有未提交變更、分支已移動或先前的 Git 操作尚未完成，就會停止。示範專案保留一份未提交變更，可試用選單和確認畫面，實際合併會被擋下。

Git 會依專案設定快轉或建立合併提交。若出現衝突，githao 會保留現場並更新工作目錄列。用 `git status` 檢查檔案，解決衝突並加入索引後執行 `git merge --continue`，或用 `git merge --abort` 取消這次合併。

## 資料範圍

- 瀏覽、篩選和 `--print` 只讀取本機資料。githao 不會自動 fetch、切換分支或推送。其他程式修改 repo 後按 `r` 更新。
- `○` 標示目前的 HEAD 提交，`●` 表示其他提交，`◇` 表示尚未提交的變更。選取列和篩選條件都不會移動 HEAD。藍、粉、綠等顏色用來追蹤目前畫面中的線路。
- 合併提交顯示相對於第一個父提交的差異。工作目錄以 HEAD 為基準，比對已追蹤檔案的合併變更。首次提交前會與空樹比對，包含 `git add` 後的編輯。尚未追蹤的項目僅列路徑，未追蹤目錄可能合併為一項。
- 發生合併衝突時，即使檔案內容已恢復成 HEAD 的版本，清單仍會標示「衝突」，直到 Git 確認衝突已解決。
- 單檔與整筆差異各自最多顯示前 1 MiB。二進位檔案僅顯示變更資訊。多條分支交會時，共用字元格的線路會以交叉符號呈現。

## 建置與驗證

執行已編譯的版本需要 Git。開發需要支援 Rust 2024 edition 的工具鏈。若要在 Linux 上重現發佈版的建置，先在同一個終端機設定目標架構和連結器。

```bash
arch=$(uname -m)
export CARGO_BUILD_TARGET="${arch/arm64/aarch64}-unknown-linux-musl"
rustup target add "$CARGO_BUILD_TARGET"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
```

一般開發可略過上述設定，直接執行下列指令。

```bash
cargo fmt --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
cargo run --release --locked -- --demo --color
```

若使用指向 `target/release/githao` 的符號連結，移動專案或執行 `cargo clean` 後需重建執行檔或更新連結。

Windows 使用 `x86_64-pc-windows-msvc` 或 `aarch64-pc-windows-msvc`。PR 和推送到 `main` 時，GitHub Actions 會在兩種原生 Windows 環境分別測試、建置、核對執行檔架構，並解壓 ZIP 執行 `githao.exe --demo --print`。若要在發版前試用，可到該次 Actions 執行頁下載 `githao-windows-x86_64` 或 `githao-windows-arm64` 成品（保留 3 天），解開外層壓縮檔及內含的預覽版 ZIP 後，在 Windows Terminal 執行 `.\githao.exe --demo --color`，確認繁體中文、分支線、右鍵和滾輪操作。

## 發佈新版

先更新 `Cargo.toml` 的版本，執行 `cargo check` 同步 `Cargo.lock`，將兩個檔案一起提交到 `main`。確認 GitHub Actions 測試通過後，在同一筆提交加上版本標籤。以下用 `0.1.1` 示範，標籤註解會成為 Release 說明。

```bash
git tag -a v0.1.1 -m "填入本版更新內容"
git push origin v0.1.1
```

[發佈流程](.github/workflows/release.yml) 只接受與執行檔版本一致的 `v主版號.次版號.修訂號`。Windows、macOS 和 Linux 的 ARM64、x86_64 六種組合都通過測試與試跑後，流程會發佈兩份 Windows ZIP、兩份 macOS ZIP、兩份 Linux `.tar.gz` 和涵蓋六個檔案的 `SHA256SUMS`。流程會重新下載公開檔案、核對校驗碼，再更新 [Homebrew Tap](https://github.com/chihhaocooly/homebrew-tap)，並在 macOS 和 Linux 的四種環境分別執行 `brew install` 與 `brew test`。

Tap 使用專屬的可寫入部署金鑰，私鑰保存在本專案的 Actions Secret `HOMEBREW_TAP_DEPLOY_KEY`。若 Release 已公開但 Tap 更新失敗，修正權限後在 GitHub Actions 重新執行失敗的工作即可。不要移動已發佈的標籤或替換壓縮檔。
