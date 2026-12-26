# ClipOn

**Ultra-Lightweight, Zero-Bloat Linux Clipboard Launcher in Pure Rust**  
**純Rust製・贅肉ゼロの超軽量Linuxクリップボードランチャー**

[![Language: Rust](https://img.shields.io/badge/Language-Rust_2021-orange.svg)](https://www.rust-lang.org/)
[![Platform: Linux](https://img.shields.io/badge/Platform-Ubuntu_22.04%2B_%7C_Linux-blue.svg)](#compatibility--os--バージョン対応表)

[English](#english) | [日本語](#日本語)

---

<a id="english"></a>

## English

### Overview

**ClipOn** is a minimalist, high-speed clipboard manager and launcher built for Ubuntu Linux (Wayland + XWayland / X11). Inspired by the effortless workflow of Windows' *Clibor* and designed as a clean alternative to heavy tools like CopyQ, ClipOn focuses strictly on **instant double-tap invocation, single-key selection, and immediate auto-paste**.

- **Zero C-Library Build Dependencies**: Pure Rust stack (`x11rb`, `evdev`, `ksni`, `eframe`/`egui`). Links only against `libc.so.6`, `libm.so.6`, and `libgcc_s.so.1`.
- **Zero Bloat**: No cloud sync, no theme/color customization clutter, no complex tagging or scripting engines.

### Key Features

1. **Double-Tap Key Trigger**: Double-tap `Shift` (or `Ctrl`, `Alt`, `Super`, or any custom key/combo) to summon the history popup in sub-milliseconds. Built-in anti-misfire state machine ignores modifier holds during normal typing (e.g., typing capital letters).
2. **Instant Keyboard Selection & `←` / `→` 3-Tab Switching**:
   - Navigate with `↑` / `↓` + `Enter`, or press a single shortcut key (`1`–`9`, `a`–`z`) to select and paste immediately.
   - Switch between **📋 History**, **📌 Group 1 (`定型句1`)**, and **📌 Group 2 (`定型句2`)** instantaneously with the `←` and `→` arrow keys.
3. **📌 Two Customizable Pinned Template Groups (`Space` / `Shift+Space`)**:
   - Press **`Space`** (or click `📌`) on any item (text, file paths, or image) to pin/move it to **Group 1** (yellow `📌`), or press **`Shift+Space`** (`Shift`-click `📌`) to pin/move it to **Group 2** (sky-blue `📌`).
   - Group names default to `"定型句1"` and `"定型句2"` and can be freely renamed in Settings (`F4`). Pinned items never expire from the ring buffer and are persisted across reboots in `~/.config/clipon/pinned.toml` (`0600`) with full backward compatibility.
4. **Auto-Paste to Active Window**: Uses a persistent `/dev/uinput` kernel virtual keyboard (with `xdotool` fallback) to send `Ctrl+v` (configurable: `Ctrl+Shift+v`, `Shift+Insert`, etc.) directly to your previous window.
5. **Text, Files & Images**:
   - **Text**: Single-line preview with newline markers (`↵`).
   - **Files (`📄 filename`)**: Paste either the absolute file path string (`path` mode) or file URI object (`file` mode).
   - **Images (`🖼️ [Image WxH]`)**: Live thumbnail preview; paste raw PNG image data (`image` mode) or a cached local PNG file path (`path` mode).
6. **Remembers Popup Position**: Move the popup anywhere by dragging the bottom hint bar or using `Super + Left Mouse Drag`; ClipOn automatically remembers and persists the exact client position to `config.toml` when closed.
7. **System Tray, Desktop Launcher & Autostart**: Top-bar `StatusNotifierItem` (AppIndicator) tray icon, GNOME desktop application entry (`clipon.desktop`), plus a 1-click checkbox for Ubuntu login autostart (`~/.config/autostart/clipon.desktop`).
8. **Bilingual GUI (`日本語` / `English`)**: Switch the UI language live from the Settings window (`🌐 日本語 / English`).

---

### Compatibility / OS・バージョン対応表

Actual runtime dynamic library links of the release binary (`ldd clipon`):
- `libc.so.6` (Maximum symbol version required: **`GLIBC_2.35`**)
- `libm.so.6`
- `libgcc_s.so.1`

| Environment / OS | Prebuilt Binary (`x86_64`) | Notes / 補足 |
| :--- | :---: | :--- |
| **Ubuntu 22.04 LTS / Pro (x86_64)** | ◎ **Native** | Primary build target (`GLIBC 2.35`, GNOME 42 Wayland + XWayland). |
| **Ubuntu 24.04 LTS+ (x86_64)** | ○ **Works directly** | Upper-compatible (`GLIBC 2.39+`). AppIndicator, XWayland, `pkexec`, and `uaccess` work out of the box. |
| **Ubuntu 20.04 LTS or older** | △ **Build from source** | Uses `GLIBC 2.31`; run `cargo build --release` on the target machine. |
| **Other Linux (Fedora / Arch / Debian / KDE)** | ○ **Works** | Requires X11/XWayland (`DISPLAY`) and OpenGL (`libGL.so.1`). If a StatusNotifierItem tray watcher is absent, ClipOn logs a warning and continues normally. |
| **ARM64 (Raspberry Pi, etc.)** | △ **Build from source** | Compile natively with `cargo build --release`. |

---

### Environment Variables & System Requirements

ClipOn checks the following environment variables and system interfaces at runtime:

| Variable / Resource | Required? | Purpose & Fallback Behavior |
| :--- | :---: | :--- |
| `DISPLAY` | **Yes** | X11 / XWayland display connection (e.g., `:0`) used by `x11rb` (XFixes event-driven clipboard monitoring) and `eframe` X11 window positioning. |
| `XDG_RUNTIME_DIR` | Recommended | Directory for the single-instance IPC socket (`$XDG_RUNTIME_DIR/clipon.sock`). Falls back to `/tmp/clipon-<uid>.sock` if unset. |
| `DBUS_SESSION_BUS_ADDRESS` | Recommended | Used by `ksni` to register the top-bar system tray icon (`org.kde.StatusNotifierItem`). If unavailable, ClipOn runs without a tray icon. |
| `XDG_CONFIG_HOME` | Optional | Config base path. Defaults to `~/.config` (`~/.config/clipon/config.toml` and `~/.config/autostart/clipon.desktop`). |
| `XDG_CACHE_HOME` | Optional | Image cache base path for `image_mode = "path"`. Defaults to `~/.cache/clipon`. |
| `HOME` | Yes | Fallback base directory when `XDG_*` variables are unset, and user font discovery (`~/.local/share/fonts`). |
| `/dev/input/event*` | Recommended | Used by `evdev` for global double-tap detection across all Wayland/X11 windows. Can be enabled with 1 click in Settings (`pkexec` udev `uaccess` rule). Falls back to X11 keymap polling if inaccessible. |
| `/dev/uinput` | Recommended | Used for kernel-level virtual keyboard auto-paste. Accessible by default on Ubuntu desktop sessions via `uaccess` ACL; falls back to `xdotool` if unavailable. |

---

### Build & Quick Start

#### 1. Instant One-Line Install (Recommended)

Run this one-liner in your terminal to automatically download and install the latest binary, application launcher icons, and desktop entries to `~/.local/bin`:

```bash
curl -fsSL https://raw.githubusercontent.com/2423gen-stack/clipon/main/install.sh | bash
```

*Or, if you prefer building from source with Cargo:*

```bash
git clone https://github.com/2423gen-stack/clipon.git
cd clipon
cargo build --release
mkdir -p ~/.local/bin
cp -f target/release/clipon ~/.local/bin/clipon
```

#### 2. Enable Global Key Monitoring on Wayland (First Time Only)

To allow double-tap detection (`Shift`×2) over native Wayland windows without running ClipOn as root:
- Launch `clipon &`, right-click the top-right tray icon → **Settings (設定)**, and click **"🔑 Enable Global Key Monitoring (1x Password)"**, **OR**
- Run the helper script once in your terminal:
  ```bash
  ./scripts/setup-input-access.sh
  ```

#### 3. CLI Usage

```text
clipon              Start background daemon (or show popup if already running)
clipon --toggle     Show clipboard history popup (starts daemon if not running)
clipon --show       Alias for --toggle
clipon --settings   Open the Settings window
clipon --quit       Cleanly stop the running ClipOn daemon
clipon --help       Print CLI help
```

---

### Changelog

#### v1.4.0 — Dual Pinned Template Groups (`Space` / `Shift+Space`) & Custom Group Names
- **Two Pinned Template Tabs (`← 📋 History` | `📌 Group 1` | `📌 Group 2 →`)**: Added a second pinned template group to the popup header bar with sequential `←` / `→` arrow navigation (`History ⇔ Pinned1 ⇔ Pinned2`) and header ellipsis + hover tooltips for long custom names.
- **`Space` & `Shift+Space` Group Assignment / Cross-Group Move**:
  - **`Space`** (`pin_key`, or click `📌`): Pins/moves the selected item to **Group 1** (yellow `📌`), or unpins if already in Group 1.
  - **`Shift+Space`** (`Shift` + `pin_key`, or `Shift`-click `📌`): Pins/moves the selected item to **Group 2** (sky-blue `📌`), or unpins if already in Group 2—guaranteeing zero duplicate membership across groups.
- **Customizable Group Names (`pinned1_name` / `pinned2_name`)**: Defaulting to `"定型句1"` and `"定型句2"`, both group names can be customized live in the Settings (`F4`) window and are persisted in `config.toml`.
- **100% Backward-Compatible `pinned.toml` & Orphan Image GC Protection**: Existing `items` entries remain in Group 1 while Group 2 is stored in `items_group2` (`skip_serializing_if = "Vec::is_empty"`), with cached PNG screenshots in both groups protected from orphan garbage collection.

#### v1.3.1 — USB Keyboard Hotplug Auto-Detection & udev `70-` Rule Order Fix
- **Automatic USB Keyboard Hotplug Detection (`src/keyhook.rs`)**: `run_evdev_loop` now checks for newly attached `/dev/input/event<N>` devices every 3 seconds and automatically re-collects keyboard devices without restarting ClipOn.
- **Fixed udev Rule Ordering (`99-` → `70-clipon-input.rules`)**: Renamed the generated udev rule from `99-clipon-input.rules` to `70-clipon-input.rules` so `TAG+="uaccess"` is evaluated *before* systemd's `/lib/udev/rules.d/73-seat-late.rules`, ensuring hotplugged USB keyboards immediately receive user read ACLs.

#### v1.3.0 — Popup Keyboard Shortcuts (`F4` / `Space` / `Esc`) & Missing-Glyph Cleanup
- **Fixed Missing-Glyph Tofu (`□`) Characters Across the UI**:
  - Removed Unicode variation selector `U+FE0F` from `🖼 [Image ...]` (`src/history.rs`) and settings labels (`🗑`, `⚠`), replaced `↵` line-break markers with ` / `, and replaced the missing `✕` glyph on the Close button with **`Esc Close`** (`Esc 閉じる`).
- **Customizable Popup Shortcuts (`F4` for Settings, `Space` for 📌 Pin Toggle)**:
  - Press **`F4`** (configurable via `popup.settings_key` or Settings UI) while the popup is open to jump straight to Settings (`⚙ Settings (F4)`).
  - Press **`Space`** (configurable via `popup.pin_key` or Settings UI) to pin/unpin the currently highlighted row without touching the mouse, with strict `egui` key consumption and focus release preventing double-activation.

#### v1.2.1 — Secure Persistent Clipboard History & Secret-Leakage Protection
- **Persistent Normal History Across Reboots**: Regular clipboard history is now automatically saved up to `max_items` and restored on startup (`~/.local/share/clipon/history.toml`, separated from `~/.config` to avoid accidental dotfiles sync leakage).
- **Hardened File I/O (`O_CREAT | O_EXCL` + `0700` / `0600`)**: All atomic writes create temporary files strictly with `0600` from creation (`create_new(true)` + `mode(0o600)` + `sync_all`), enforce `0700` on private directories, and reject symlinks and oversized files on both read and write to prevent TOCTOU, symlink attacks, and DoS.
- **Automatic Password Manager & Secret Exclusion**:
  - Skips clipboard items carrying X11 password manager hints (`x-kde-passwordManagerHint`, `application/x-kde-passwordManagerHint` used by KeePassXC, Bitwarden, etc.).
  - Automatically skips persisting sensitive text patterns (PEM private keys, GitHub/OpenAI/Anthropic/Stripe/AWS/Slack/GitLab/Google API tokens, JWTs) and oversized texts (`> 1 MiB`) to disk.
- **Orphaned Image Cache GC & Settings Controls**: Unreferenced cached PNG screenshots are automatically deleted when items roll out of history. Added a **"Persist clipboard history across reboots"** toggle (default: ON) and a **"Clear All History Now"** button in Settings.

#### v1.2.0 — 📌 Pinned Templates Tab & `←` / `→` Arrow Tab Switching
- **📌 Pin Any History Item as a Template**: Added a high-contrast `📌` toggle button to each row. Clicking `📌` pins (or unpins) the item into the **📌 Pinned (定型句)** tab so frequently used snippets, paths, or images are permanently protected from rolling out of the history buffer. Fixed button hit-testing separation from row selection so pinning is instant and reliable.
- **Instant `←` / `→` Keyboard Tab Navigation**: Press `→` in the popup to switch to the **📌 Pinned** tab, and press `←` to return to **📋 History** (or click the tab headers directly). All single-key shortcuts (`1`–`9`, `a`–`z`) and `↑` / `↓` + `Enter` auto-paste work identically in both tabs.
- **Atomic Persistence (`pinned.toml`)**: Pinned templates (including cached PNG images) are saved atomically with `0600` owner-only permissions to `~/.config/clipon/pinned.toml` and automatically restored on daemon startup.
- **Desktop Application Launcher Integration**: Added freedesktop `.desktop` entry and multi-resolution PNG / scalable SVG icons (`assets/`), with absolute icon path resolution ensuring launcher icons render reliably on Ubuntu GNOME.

#### v1.1.2 — Popup Window Upward Drift Fix
- **Fixed Popup Window Drifting Upward on Each Open**: Under X11 / XWayland (such as GNOME Mutter), `winit`'s `outer_rect` subtracts cached `_NET_FRAME_EXTENTS` (decorated title-bar height, ~37 px) from `XTranslateCoordinates` even on frameless (`Decorations(false)`) popup windows, whereas `OuterPosition` (`XConfigureWindow`) positions the client area directly. Reading `outer_rect` on close created a negative feedback loop (`y' = y - 37`) that shifted the popup upward on every invocation until it hit the top bar. ClipOn now tracks `inner_rect` (true client root coordinates), enforces a top-panel safety margin (`32 px`), and supports dragging the popup directly via its footer hint bar.

#### v1.1.1 — XKB `ctrl:swapcaps` & Custom Modifier Map Fix
- **Fixed CapsLock Toggling ON & Raw `'v'` Input on Auto-Paste**: On systems with XKB modifier remapping (such as `ctrl:swapcaps` or `ctrl:nocaps`, where physical `KEY_LEFTCTRL` is mapped to `Caps_Lock`), emitting `KEY_LEFTCTRL` via `/dev/uinput` previously caused the compositor to toggle CapsLock ON and type an unmodified `'v'`. `AutoPaster` and `KeyHook` now dynamically query the X11/XWayland modifier map (`GetModifierMapping`) via `ActiveModifierMap` and resolve `Ctrl` to a non-Lock physical keycode (preferring `KEY_RIGHTCTRL` or `KEY_CAPSLOCK`), with stabilized inter-event settle timing (`8 ms`).

#### v1.1.0 — Security Hardening & State Machine Self-Healing

- **IPC Socket Hardening (`0600`)**: The Unix domain socket (`$XDG_RUNTIME_DIR/clipon.sock` or `/tmp/clipon-<uid>.sock`) is now strictly locked to owner-only permissions (`0600`) upon binding, preventing unauthorized local users on multi-user systems from sending `QUIT` or UI disruption commands.
- **Private Image Cache & Config Permissions (`0700` / `0600`)**: The image cache directory (`~/.cache/clipon`) is now enforced at `0700` and all cached PNG screenshots and atomic config writes (`config.toml`) are enforced at `0600`, protecting sensitive clipboard screenshots from local information disclosure.
- **State Machine Self-Healing (Orphaned Ghost Key Purge)**: `TriggerDetector` now tracks per-key press timestamps and automatically purges stale held-key states (`> 2000 ms`) if the OS drops a `KeyRelease` event (e.g., during suspend/resume, compositor focus grabs, or USB reconnects), preventing permanent trigger deadlocks.
- **100% Safe Rust Guarantee (`#![forbid(unsafe_code)]`)**: Enforced compile-time prohibition of `unsafe` blocks across the entire library and binary crate.

---

<a id="日本語"></a>

## 日本語

### 概要

**ClipOn** は、Ubuntu 22.04 LTS 以降（Wayland + XWayland / X11）向けに設計された、**「思考のリズムを1ミリも邪魔しない」** 純Rust製の超軽量クリップボードランチャーです。  
Windowsの名作『Clibor』のような直感的な動線をLinuxネイティブで実現し、CopyQ等の重厚長大なツールの煩雑さを排除しています。

### 主な特徴

1. **任意キーの連続叩き（ダブルタップ）で0.001秒ポップアップ**:
   - デフォルトは `Shift` 2回押し（設定画面で「キーを押して設定」により任意のキー・タップ回数・間隔に変更可能）。
   - 通常タイピング中（例：`Shift` を押しながら大文字を入力したとき等）は他キー混入を検知してカウントをリセットするため、**誤爆ゼロ**で動作します。
2. **直感的なキー選択 ＆ `←` `→` 3タブ切り替え**:
   - `↑` / `↓` キー ＋ `Enter`、または各行の **`1`〜`9` / `a`〜`z` の単打** で即確定し、`/dev/uinput` 仮想キーボードで直前のウィンドウへ `Ctrl+v`（変更可能）を自動送出します。
   - **`←` / `→` キーで「📋 履歴」⇔「📌 定型句1」⇔「📌 定型句2」の3タブを順番に瞬時切り替え**られます。
3. **📌 2グループ対応ピン留め定型句（`Space` / `Shift+Space`・名前変更可能）**:
   - 選択行で **`Space`**（または `📌` クリック）を押すと **グループ1（黄色 `📌`）** へ登録／移動し、**`Shift+Space`**（または `Shift`＋`📌` クリック）を押すと **グループ2（水色 `📌`）** へ登録／移動できます（同じグループで再押下すると固定解除）。
   - グループ名はデフォルトで `「定型句1」「定型句2」` となっており、設定画面（`F4`）から自由な名前へ変更可能です。固定された定型句は `~/.config/clipon/pinned.toml`（権限 `0600`・旧データ完全互換）へ自動保存され、PC再起動後も維持されます。
4. **テキスト・ファイル・画像（サムネイル付き）対応**:
   - **ファイル (`📄 filename`)**: 絶対パス文字列（`path`）またはファイル実体URI（`file`）として転送可能。
   - **画像 (`🖼️ [画像 WxH]`)**: ポップアップ内に縮小サムネイルを表示。画像データ貼り付け（`image`）または一時保存したPNGパス文字列（`path`）を切り替え可能。
5. **ポップアップ表示位置の自動記憶**:
   - フッターガイド部分のドラッグまたは `Super + マウス左ドラッグ` で履歴窓を見やすい場所へ移動して閉じると、その座標を `config.toml` に自動保存し、次回（PC再起動後も含む）から同じ場所に出現します。
6. **システムトレイ常駐・デスクトップランチャー登録・OS自動起動**:
   - Ubuntu トップバー（AppIndicator / StatusNotifierItem）にアイコンが常駐し、右クリックから **「表示」「設定」「終了」** を選択可能。
   - 設定画面のチェックボックス1つで `~/.config/autostart/clipon.desktop` を自動生成・削除します。
7. **日本語 / 英語 UI リアルタイム切り替え**:
   - 設定画面右上の `🌐 日本語 / English` ラジオボタンから、表示言語を即座に切り替えられます。

---

### クイックインストール・導入方法

ターミナルで以下の **1行コマンド（ワンライナー）** を実行するだけで、最新のビルド済みバイナリ、デスクトップランチャー用アイコン、`.desktop` エントリが `~/.local/bin` へ自動配備されます：

```bash
curl -fsSL https://raw.githubusercontent.com/2423gen-stack/clipon/main/install.sh | bash
```

*※ソースコードから自分でビルドしたい場合:*
```bash
git clone https://github.com/2423gen-stack/clipon.git
cd clipon
cargo build --release
mkdir -p ~/.local/bin
cp -f target/release/clipon ~/.local/bin/clipon
```

---

### 環境変数・システム要件チェック一覧

| 環境変数 / リソース | 必須 | 用途および未設定時のフォールバック挙動 |
| :--- | :---: | :--- |
| `DISPLAY` | **必須** | X11 / XWayland 接続先（例: `:0`）。`x11rb`（XFixes イベント駆動クリップボード監視）およびウィンドウ座標制御に使用します。 |
| `XDG_RUNTIME_DIR` | 推奨 | 多重起動防止・CLI通信用のUNIXドメインソケット（`$XDG_RUNTIME_DIR/clipon.sock`）配置先。未設定時は `/tmp/clipon-<uid>.sock` を使用します。 |
| `DBUS_SESSION_BUS_ADDRESS` | 推奨 | トップバーへのトレイアイコン登録（`org.kde.StatusNotifierItem`）に使用します。未接続環境でも警告のみで本体機能は動作します。 |
| `XDG_CONFIG_HOME` | 任意 | 設定保存先基底（既定: `~/.config` → `~/.config/clipon/config.toml`, `pinned.toml`）。 |
| `XDG_CACHE_HOME` | 任意 | 画像パスモードおよび定型句画像用の一時PNG保存先（既定: `~/.cache/clipon`）。 |
| `HOME` | 必須 | `XDG_*` 未設定時の基底パスおよび日本語フォント探索（`~/.local/share/fonts`）に使用します。 |
| `/dev/input/event*` | 推奨 | Wayland全画面での `Shift`×2 検知（`evdev`）に使用します。設定画面の「🔑 全画面キー監視を有効化」ボタンからワンクリックで権限設定（`uaccess` udevルール）が可能です。 |
| `/dev/uinput` | 推奨 | カーネル仮想キーボードによる自動ペースト送出に使用します（Ubuntuデスクトップ環境では標準ACLでアクセス可能、不可時は `xdotool` へ自動フォールバック）。 |

---

### 設定ファイル仕様 (`~/.config/clipon/config.toml`)

```toml
[trigger]
key = "Shift"       # 呼び出しキー ("Shift", "Control", "Alt", "Super", または任意キー)
tap_count = 2       # タップ回数 (1〜3)
interval_ms = 350   # 連続タップ判定間隔 (80〜2000 ms)

[history]
max_items = 25      # 保持・表示する最大履歴件数 (5〜200)
persist = true      # 再起動後も通常履歴を ~/.local/share/clipon/history.toml に保存・復元するか

[paste]
auto_paste = true   # 選択後に直前ウィンドウへ自動貼り付けするか
paste_key = "Ctrl+v" # 送出する貼り付けキー ("Ctrl+v", "Ctrl+Shift+v", "Shift+Insert" 等)

[media]
file_mode = "path"  # ファイル選択時: "path" (絶対パス文字列) | "file" (ファイルURI)
image_mode = "image" # 画像選択時: "image" (画像データ) | "path" (キャッシュPNGパス)

[popup]
pos_x = 640             # 前回閉じたポップアップ X 座標 (未設定時は自動配置)
pos_y = 320             # 前回閉じたポップアップ Y 座標
settings_key = "F4"     # ポップアップ内で設定画面を開くショートカットキー (既定: "F4")
pin_key = "Space"       # ポップアップ内で選択行を定型句1へ固定/解除するキー (既定: "Space", Shift併用で定型句2)
pinned1_name = "定型句1" # 定型句グループ1の表示名 (既定: "定型句1", 最大24文字)
pinned2_name = "定型句2" # 定型句グループ2の表示名 (既定: "定型句2", 最大24文字)

[ui]
language = "ja"     # UI表示言語: "ja" (日本語) | "en" (English)
```

---

### 更新履歴 (Changelog)

#### v1.4.0 — 📌 定型句2グループ化（`Space` / `Shift+Space`）＆ グループ名カスタマイズ対応
- **定型句タブの2グループ拡張（`← 📋 履歴` | `📌 定型句1` | `📌 定型句2 →`）**: ポップアップ上部のタブバーに2つ目の定型句グループを追加し、`←` / `→` キーで `履歴 ⇔ 定型句1 ⇔ 定型句2` をシームレスに往復切り替えできるようになりました（長尺グループ名設定時もタブ幅を自動省略しホバーで全文表示）。
- **`Space` / `Shift+Space` によるグループ振り分け・グループ間移動**:
  - **`Space`**（`pin_key` 単体または `📌` クリック）: 選択行を **グループ1（黄色 `📌`）** へ固定／グループ2から移動（既にグループ1なら固定解除）。
  - **`Shift+Space`**（`Shift` + `pin_key` または `Shift`+`📌` クリック）: 選択行を **グループ2（水色 `📌`）** へ固定／グループ1から移動（既にグループ2なら固定解除）。二重所属が起きない排他移動を保証しています。
- **定型句グループ名の自由変更（`pinned1_name` / `pinned2_name`）**: デフォルト名 `「定型句1」「定型句2」` を設定画面（`F4`）から任意の名称へ変更・リアルタイム保存できるようになりました。
- **既存 `pinned.toml` 完全後方互換 ＆ 画像キャッシュ GC 保護**: 既存の定型句データは自動的にグループ1としてそのまま引き継がれ、グループ2の画像定型句も孤立画像キャッシュGCから確実に保護されます。

#### v1.3.1 — USB キーボード後挿し（ホットプラグ）自動追従 ＆ udev ルール順序修正
- **稼働中のキーボード追加接続（ホットプラグ）自動検出 (`src/keyhook.rs`)**: `evdev` 監視ループ内で 3 秒ごとに `/dev/input/event<数字>` の追加を軽量確認し、新しく接続された USB キーボードを ClipOn 再起動なしで自動的に監視対象へ取り込むよう改善しました。
- **udev ルールの評価順序バグ修正 (`99-` → `70-clipon-input.rules`)**: `TAG+="uaccess"` が systemd の `73-seat-late.rules` より先に評価されるようルールファイル番号を `70-` 番台へ変更（既存の `99-clipon-input.rules` も自動削除）。後挿しした USB メカニカルキーボード等へ即座に読み取り ACL が付与されるようにしました。

#### v1.3.0 — 文字化け（豆腐 `□`）一掃 ＆ ポップアップ内ショートカット（`F4` / `Space` / `Esc`）対応
- **UI 内の文字化け（豆腐 `□`）を完全解消**:
  - 画像ラベル `🖼️` や設定画面の絵文字に含まれていた不可視異体字セレクタ（`U+FE0F`）を除去し、改行表示の `↵` を ` / ` へ、閉じるボタンの `✕` を **`Esc 閉じる`** 表記へ刷新しました。
- **ポップアップ内ショートカット割り当て（既定 `F4` / `Space`・設定画面から変更可能）**:
  - ポップアップ表示中に **`F4`** キーで設定画面を開けるようになりました（ボタンも `⚙ 設定 (F4)` と連動表示）。
  - 選択（ハイライト）中の履歴行に対して **`Space`** キーを押すだけで、`📌` 定型句の固定／解除をワンタッチで行えるようになりました（キー消費＆フォーカス解放により、`egui` ボタンとの二重発火・トグル相殺も完全に防止）。

#### v1.2.1 — 通常履歴のセキュア永続化 ＆ 機密情報漏洩防御アップデート
- **PC再起動後の通常履歴自動復元 (`~/.local/share/clipon/history.toml`)**: 定型句に登録していない通常のクリップボード履歴も、設定上限（`max_items`）まで自動保存され、PC再起動後もそのまま復元されるようになりました。dotfiles 同期等での誤公開を防ぐため、設定ファイル（`~/.config/clipon/`）とは分離した XDG データ領域へ保存します。
- **ファイルI/Oの脆弱性対策強化（TOCTOU・シンボリックリンク攻撃遮断）**: 保存ディレクトリを `0700`、ファイル作成を `O_CREAT | O_EXCL` ＋ `0600`（作成瞬間から他ユーザー読み取り不可）＋ `sync_all` の原子的置換へ統一。読み込み・書き込み・削除のすべてでシンボリックリンクを拒否し、異常サイズファイルに対する上限チェックを導入しました。
- **パスワードマネージャー＆機密テキストの自動除外**:
  - KeePassXC / Bitwarden 等のパスワードマネージャーが付与する X11 機密ヒント（`x-kde-passwordManagerHint` 等）を検知した場合、履歴への取り込みと保存を完全にスキップします。
  - SSH/TLS秘密鍵ヘッダや主要APIトークン（GitHub / OpenAI / Anthropic / Stripe / AWS / Slack / GitLab / Google / JWT）および 1 MiB 超の巨大テキストは、ディスク永続化対象から自動的に除外します。
- **孤立画像キャッシュの自動削除（GC）＆ 設定UI追加**: 履歴上限から押し出されたスクリーンショットの孤立PNGキャッシュを自動削除します。設定画面に「再起動後も通常履歴を保持する」チェックボックス（既定ON）と「🗑️ 通常履歴を今すぐ全消去（保存ファイルも削除）」ボタンを追加しました。

#### v1.2.0 — 📌 ピン留め定型句タブ ＆ `←` `→` キータブ切り替え機能
- **📌 クリックによる定型句固定・解除**: 履歴画面の各行左端に高コントラストな `📌` ボタンを追加。クリックするとそのコピー（テキスト・ファイル・画像）が定型句として固定され（固定中は黄色に点灯）、再クリックで解除できます。行選択のクリック判定エリアとピン留めボタンのヒットテストを分離し、誤タップなく快適・確実に固定化できるように最適化しました。
- **`←` / `→` キーによる「📋 履歴」⇔「📌 定型句」タブ切り替え**: ポップアップ表示中に `→` キーで「📌 定型句」タブへ移動し、`←` キーで「📋 履歴」タブへ戻れる直感的なキーボードナビゲーションを実装（タブのマウスクリックでも切替可能）。定型句タブでも `↑` `↓` + `Enter` や `1`〜`9`, `a`〜`z` 単打による即時自動貼り付けが可能です。
- **定型句の自動永続化 (`pinned.toml`)**: 固定した定型句は `~/.config/clipon/pinned.toml`（所有者限定権限 `0600`）へ原子的に保存され、ClipOn や OS を再起動しても消えずに保持されます。
- **デスクトップアプリランチャー連携 ＆ アイコン表示**: Ubuntu / GNOME アプリケーションランチャー用の `.desktop` ファイルおよびマルチ解像度 PNG（16x16〜512x512）/ SVG アイコンを同梱。GNOME環境で確実にアイコンが表示されるよう、絶対パス参照とアイコン配置を整備しました。

#### v1.1.2 — ポップアップ表示位置の上方ドリフト修正
- **履歴ウィンドウを開くたびに表示位置が画面上部へずれていく不具合を修正**: X11 / XWayland（GNOME Mutter 等）環境において、フレームレス（`Decorations(false)`）ウィンドウであっても `winit` の `outer_rect` がキャッシュ済みの `_NET_FRAME_EXTENTS`（タイトルバー高さ約 37px）を減算して返す一方、`OuterPosition`（`XConfigureWindow`）はクライアント座標へ直接配置するため、開閉のたびに Y 座標が約 37px ずつ上方へせり上がる負のフィードバックループが発生していました。座標の追跡・永続化に実クライアント座標（`inner_rect`）を使用するよう修正し、上端パネル安全マージン（`32 px`）の適用およびフッターガイドのドラッグ移動対応を追加しました。

#### v1.1.1 — XKB `ctrl:swapcaps`（Ctrl / CapsLock 入れ替え環境）対応修正
- **自動ペースト時に CapsLock が ON になり生文字 `'v'` が入力される不具合を修正**: OS側で `ctrl:swapcaps` 等の XKB キーマップオプションが有効な環境では、物理スキャンコード `KEY_LEFTCTRL` (evdev 29) が OS のコンポジタによって `Caps_Lock` に変換されるため、`/dev/uinput` からの自動ペースト時に CapsLock が点灯し、修飾なしの `'v'` が打たれる問題がありました。`ActiveModifierMap` により X11/XWayland の実モディファイアマッピング (`GetModifierMapping`) を動的照会し、`Caps_Lock` (`Lock` 修飾) に割り当てられていない有効な物理キー（`KEY_RIGHTCTRL` または `KEY_CAPSLOCK`）へ自動解決するよう修正しました（併せて修飾キー押下〜主キー押下間の同期ディレイを `8 ms` へ最適化）。

#### v1.1.0 — セキュリティ要塞化 ＆ ステートマシン自己治癒アップデート
- **IPC ソケットの権限制限 (`0600`)**: UNIXドメインソケット（`$XDG_RUNTIME_DIR/clipon.sock` または `/tmp/clipon-<uid>.sock`）のパーミッションをバインド直後に所有者限定 (`0600`) へ厳格化し、マルチユーザー環境における他ユーザーからの不正コマンド送信（`QUIT` や画面表示妨害）をカーネルレベルで遮断。
- **画像キャッシュ ＆ 設定ファイルのプライバシー保護 (`0700` / `0600`)**: 画像キャッシュディレクトリ (`~/.cache/clipon`) を `0700`、一時保存されるPNG画像および原子的設定ファイル書き込み (`config.toml`) を `0600` に統一し、機密性の高いスクリーンショット等のローカル漏洩を防止。
- **トリガー検知ステートマシンの自己治癒機構（幽霊キー自動パージ）**: OSのスリープ復帰・ウィンドウフォーカス切り替え・USBキーボード瞬断等で `KeyRelease` イベントが欠落した際、`held_keys` に残留した幽霊キー（`2,000 ms` 超過）を次のキー押下時に自動パージし、`Shift`×2 が永久不発になるデッドロックを解消。
- **完全 Safe Rust 保証 (`#![forbid(unsafe_code)]`)**: ライブラリおよびバイナリ全体で `unsafe` コードをコンパイルレベルで完全禁止。
