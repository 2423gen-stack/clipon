//! ClipOn の設定ファイル (`config.toml`) および OS 自動起動管理モジュール。

use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// `tap_count` の許容最小値。
const MIN_TAP_COUNT: u8 = 1;
/// `tap_count` の許容最大値。
const MAX_TAP_COUNT: u8 = 3;
/// `interval_ms` の許容最小値（ミリ秒）。
const MIN_INTERVAL_MS: u64 = 80;
/// `interval_ms` の許容最大値（ミリ秒）。
const MAX_INTERVAL_MS: u64 = 2000;
/// `max_items` の許容最小値。
const MIN_MAX_ITEMS: usize = 1;
/// `max_items` の許容最大値。
const MAX_MAX_ITEMS: usize = 500;

/// デフォルトの呼び出しキー名。
const DEFAULT_TRIGGER_KEY: &str = "Shift";
/// デフォルトの貼り付けキー表記。
const DEFAULT_PASTE_KEY: &str = "Ctrl+v";
/// ポップアップ表示中に設定画面を開くデフォルトショートカットキー。
pub const DEFAULT_POPUP_SETTINGS_KEY: &str = "F4";
/// ポップアップ表示中に選択行を定型句固定／解除するデフォルトショートカットキー。
pub const DEFAULT_POPUP_PIN_KEY: &str = "Space";
/// 定型句グループ1のデフォルト表示名。
pub const DEFAULT_PINNED1_NAME: &str = "定型句1";
/// 定型句グループ2のデフォルト表示名。
pub const DEFAULT_PINNED2_NAME: &str = "定型句2";
/// 定型句グループ名の最大許容文字数。
const MAX_GROUP_NAME_CHARS: usize = 24;

/// アプリケーション全体の設定。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// 呼び出しトリガー設定。
    pub trigger: TriggerConfig,
    /// クリップボード履歴の保持設定。
    pub history: HistoryConfig,
    /// 選択後の自動貼り付け設定。
    pub paste: PasteConfig,
    /// ファイルおよび画像の転送モード設定。
    pub media: MediaConfig,
    /// ポップアップウィンドウの表示位置記憶設定。
    pub popup: PopupConfig,
    /// UI 表示言語設定。
    pub ui: UiConfig,
}

/// 呼び出しトリガーのキーおよびタップ判定設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerConfig {
    /// 呼び出しキー名（例: `"Shift"`, `"Control"`, `"Alt"`）。
    pub key: String,
    /// 判定タップ数（`1..=3`）。
    pub tap_count: u8,
    /// 連続タップ判定の最大間隔（ミリ秒、`80..=2000`）。
    pub interval_ms: u64,
}

/// クリップボード履歴の保持件数および永続化設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryConfig {
    /// 保持・表示する最大履歴件数（`1..=500`）。
    pub max_items: usize,
    /// PC 再起動後も通常履歴をディスク (`~/.local/share/clipon/history.toml`) へ保存・復元するか。
    pub persist: bool,
}

/// 選択決定後の貼り付け動作設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PasteConfig {
    /// 選択後に直前ウィンドウへ自動貼り付けを実行するか。
    pub auto_paste: bool,
    /// 貼り付け時に送出するキー表記（例: `"Ctrl+v"`, `"Shift+Insert"`）。
    pub paste_key: String,
}

/// ファイルコピー選択時の転送モード。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileMode {
    /// 絶対パス文字列としてクリップボードへ転送する。
    #[default]
    Path,
    /// ファイル実体（URIリスト等）としてクリップボードへ転送する。
    File,
}

/// 画像コピー選択時の転送モード。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageMode {
    /// 画像バイナリデータのままクリップボードへ転送する。
    #[default]
    Image,
    /// 一時保存した画像ファイルの絶対パス文字列を転送する。
    Path,
}

/// ファイルおよび画像の転送モード設定。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    /// ファイルコピー選択時のモード。
    pub file_mode: FileMode,
    /// 画像コピー選択時のモード。
    pub image_mode: ImageMode,
}

/// ポップアップウィンドウの表示位置記憶およびポップアップ内ショートカット設定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PopupConfig {
    /// 前回閉じたときの X 座標（論理ピクセル）。`None` の場合は自動配置。
    pub pos_x: Option<i32>,
    /// 前回閉じたときの Y 座標（論理ピクセル）。`None` の場合は自動配置。
    pub pos_y: Option<i32>,
    /// ポップアップ内で設定画面を開くショートカットキー（既定: `"F4"`）。
    pub settings_key: String,
    /// ポップアップ内で選択中の履歴行を定型句固定／解除するショートカットキー（既定: `"Space"`）。
    pub pin_key: String,
    /// 定型句グループ1のタブ表示名（既定: `"定型句1"`）。
    pub pinned1_name: String,
    /// 定型句グループ2のタブ表示名（既定: `"定型句2"`）。
    pub pinned2_name: String,
}

impl Default for PopupConfig {
    fn default() -> Self {
        Self {
            pos_x: None,
            pos_y: None,
            settings_key: DEFAULT_POPUP_SETTINGS_KEY.to_string(),
            pin_key: DEFAULT_POPUP_PIN_KEY.to_string(),
            pinned1_name: DEFAULT_PINNED1_NAME.to_string(),
            pinned2_name: DEFAULT_PINNED2_NAME.to_string(),
        }
    }
}

/// UI の表示言語。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    /// 日本語表示。
    #[default]
    Ja,
    /// 英語表示。
    En,
}

/// UI 表示に関する最小設定。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// 表示言語（`"ja"` または `"en"`）。
    pub language: UiLanguage,
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            key: DEFAULT_TRIGGER_KEY.to_string(),
            tap_count: 2,
            interval_ms: 350,
        }
    }
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            max_items: 25,
            persist: true,
        }
    }
}

impl Default for PasteConfig {
    fn default() -> Self {
        Self {
            auto_paste: true,
            paste_key: DEFAULT_PASTE_KEY.to_string(),
        }
    }
}

impl AppConfig {
    /// 設定値を安全な範囲・形式へ正規化する。
    pub fn sanitize(&mut self) {
        let trimmed_key = self.trigger.key.trim();
        if trimmed_key.is_empty() {
            self.trigger.key = DEFAULT_TRIGGER_KEY.to_string();
        } else {
            self.trigger.key = trimmed_key.to_string();
        }

        self.trigger.tap_count = self.trigger.tap_count.clamp(MIN_TAP_COUNT, MAX_TAP_COUNT);
        self.trigger.interval_ms = self
            .trigger
            .interval_ms
            .clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
        self.history.max_items = self.history.max_items.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS);

        let trimmed_paste = self.paste.paste_key.trim();
        if trimmed_paste.is_empty() {
            self.paste.paste_key = DEFAULT_PASTE_KEY.to_string();
        } else {
            self.paste.paste_key = trimmed_paste.to_string();
        }

        let trimmed_settings_key = self.popup.settings_key.trim();
        if trimmed_settings_key.is_empty() {
            self.popup.settings_key = DEFAULT_POPUP_SETTINGS_KEY.to_string();
        } else {
            self.popup.settings_key = trimmed_settings_key.to_string();
        }

        let trimmed_pin_key = self.popup.pin_key.trim();
        if trimmed_pin_key.is_empty() {
            self.popup.pin_key = DEFAULT_POPUP_PIN_KEY.to_string();
        } else {
            self.popup.pin_key = trimmed_pin_key.to_string();
        }

        // 設定キーとピン留めキーが同一キー（Insert/Ins, Delete/Del 等のエイリアス含む）で
        // 衝突している場合は安全な代替へ自動分離する。
        if normalize_popup_key_alias(&self.popup.settings_key)
            == normalize_popup_key_alias(&self.popup.pin_key)
        {
            if normalize_popup_key_alias(&self.popup.settings_key) == "space" {
                self.popup.pin_key = DEFAULT_POPUP_SETTINGS_KEY.to_string();
            } else {
                self.popup.pin_key = DEFAULT_POPUP_PIN_KEY.to_string();
            }
        }

        self.popup.pinned1_name =
            sanitize_group_name(&self.popup.pinned1_name, DEFAULT_PINNED1_NAME);
        self.popup.pinned2_name =
            sanitize_group_name(&self.popup.pinned2_name, DEFAULT_PINNED2_NAME);
    }

    /// 指定パスから `config.toml` を読み込む。ファイルが存在しない場合はデフォルト設定を返す。
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let Some(bytes) = read_file_secure_limited(path, 1024 * 1024)? else {
            return Ok(Self::default());
        };
        let raw = String::from_utf8(bytes).map_err(|err| {
            format!(
                "設定ファイルの UTF-8 デコードに失敗しました ({}): {err}",
                path.display()
            )
        })?;

        let mut cfg: Self = toml::from_str(&raw).map_err(|err| {
            format!(
                "設定ファイル (TOML) の解析に失敗しました ({}): {err}",
                path.display()
            )
        })?;
        cfg.sanitize();
        Ok(cfg)
    }

    /// 設定を TOML 形式で指定パスへ原子的に保存する。
    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        let mut normalized = self.clone();
        normalized.sanitize();
        let serialized = toml::to_string_pretty(&normalized)
            .map_err(|err| format!("設定の TOML シリアライズに失敗しました: {err}"))?;
        atomic_write_file_secure(path, serialized.as_bytes(), true)
    }

    /// デフォルトの設定ファイルパス（`~/.config/clipon/config.toml`）を返す。
    pub fn default_config_path() -> PathBuf {
        xdg_config_dir().join("clipon").join("config.toml")
    }

    /// デフォルトの定型句（ピン留め履歴）保存ファイルパス（`~/.config/clipon/pinned.toml`）を返す。
    pub fn default_pinned_path() -> PathBuf {
        xdg_config_dir().join("clipon").join("pinned.toml")
    }

    /// デフォルトの通常履歴永続化ファイルパス（`~/.local/share/clipon/history.toml`）を返す。
    ///
    /// 設定ディレクトリ (`~/.config`) と分離することで、dotfiles 同期等での誤公開を防ぐ。
    pub fn default_history_path() -> PathBuf {
        xdg_data_dir().join("clipon").join("history.toml")
    }

    /// デフォルトのキャッシュディレクトリパス（`~/.cache/clipon`）を返す。
    pub fn default_cache_dir() -> PathBuf {
        xdg_cache_dir().join("clipon")
    }
}

/// XDG Autostart の `.desktop` ファイル配置パス（`~/.config/autostart/clipon.desktop`）を返す。
pub fn autostart_desktop_path() -> PathBuf {
    xdg_config_dir().join("autostart").join("clipon.desktop")
}

/// 指定パスの自動起動 `.desktop` ファイルが有効状態で存在するか判定する。
pub fn is_autostart_enabled_at(path: &Path) -> bool {
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    let mut gnome_disabled = false;
    let mut hidden = false;
    for line in content.lines().map(str::trim) {
        if line.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false") {
            gnome_disabled = true;
        } else if line.eq_ignore_ascii_case("Hidden=true") {
            hidden = true;
        }
    }
    !gnome_disabled && !hidden
}

/// 指定パスに対して自動起動 `.desktop` ファイルを作成または削除する。
pub fn set_autostart_at(path: &Path, exec_path: &Path, enabled: bool) -> Result<(), String> {
    if enabled {
        let content = render_desktop_entry(exec_path);
        atomic_write_file_secure(path, content.as_bytes(), false)
    } else {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!(
                "自動起動ファイルの削除に失敗しました ({}): {err}",
                path.display()
            )),
        }
    }
}

/// 実行ファイルパスから XDG Autostart 用の `.desktop` エントリ文字列を生成する。
pub fn render_desktop_entry(exec_path: &Path) -> String {
    let quoted_exec = quote_desktop_exec_path(exec_path);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=ClipOn\n\
         Comment=超軽量クリップボードランチャー\n\
         Exec={quoted_exec}\n\
         Icon=/home/gen/.local/share/icons/clipon.png\n\
         Terminal=false\n\
         Categories=Utility;\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// ポップアップ内ショートカットキー名の比較用正規化（エイリアス `ins`/`del` 統一）を行う。
fn normalize_popup_key_alias(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ins" => "insert".to_string(),
        "del" => "delete".to_string(),
        other => other.to_string(),
    }
}

/// 定型句グループ表示名を安全な形式（制御文字・VS16・欠落グリフ除去・長さ制限・空文字時は既定名）へ正規化する。
fn sanitize_group_name(raw: &str, default_name: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !matches!(c, '\u{fe0f}' | '\u{21b5}' | '\u{2715}'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return default_name.to_string();
    }
    trimmed.chars().take(MAX_GROUP_NAME_CHARS).collect()
}

/// ユーザー設定ディレクトリ（通常 `~/.config`）を取得する。
fn xdg_config_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        return base.config_dir().to_path_buf();
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config");
    }
    PathBuf::from(".config")
}

/// ユーザーキャッシュディレクトリ（通常 `~/.cache`）を取得する。
fn xdg_cache_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        return base.cache_dir().to_path_buf();
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".cache");
    }
    PathBuf::from(".cache")
}

/// ユーザーローカルデータディレクトリ（通常 `~/.local/share`）を取得する。
fn xdg_data_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        return base.data_local_dir().to_path_buf();
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share");
    }
    PathBuf::from(".local").join("share")
}

/// Desktop Entry の `Exec=` フィールド向けにパス文字列を安全にクォートする。
fn quote_desktop_exec_path(exec_path: &Path) -> String {
    let raw = exec_path.to_string_lossy();
    let needs_quote = raw.is_empty()
        || raw
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | '$' | '`' | '%'));
    if !needs_quote {
        return raw.into_owned();
    }

    let mut escaped = String::with_capacity(raw.len() + 2);
    escaped.push('"');
    for ch in raw.chars() {
        match ch {
            '"' | '\\' | '$' | '`' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            '%' => escaped.push_str("%%"),
            _ => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

/// 一時ファイル名衝突回避用の単調増加カウンタ。
static TMP_FILE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 同一ディレクトリ内に `O_CREAT | O_EXCL` かつ所有者限定権限 (`0600`) で一時ファイルを作成し、
/// 同期書き込み後に原子的に置換する。
///
/// - `restrict_parent_dir` が `true` の場合、親ディレクトリがシンボリックリンクでないことを検証し `0700` へ制限する。
/// - 保存先 `path` 自体がシンボリックリンクとして存在している場合は、シンボリックリンク攻撃防止のためエラーを返す。
pub fn atomic_write_file_secure(
    path: &Path,
    content: &[u8],
    restrict_parent_dir: bool,
) -> Result<(), String> {
    use std::fs::OpenOptions;
    use std::io::Write as _;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::sync::atomic::Ordering;

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|err| {
        format!(
            "親ディレクトリの作成に失敗しました ({}): {err}",
            parent.display()
        )
    })?;

    if restrict_parent_dir {
        let parent_meta = std::fs::symlink_metadata(parent).map_err(|err| {
            format!(
                "親ディレクトリのメタデータ取得に失敗しました ({}): {err}",
                parent.display()
            )
        })?;
        if parent_meta.file_type().is_symlink() || !parent_meta.file_type().is_dir() {
            return Err(format!(
                "セキュリティ保護のため、シンボリックリンクまたは非ディレクトリ配下へは保存できません ({})",
                parent.display()
            ));
        }
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700)).map_err(|err| {
            format!(
                "親ディレクトリの権限設定 (0700) に失敗しました ({}): {err}",
                parent.display()
            )
        })?;
    }

    if let Ok(existing_meta) = std::fs::symlink_metadata(path) {
        if existing_meta.file_type().is_symlink() {
            return Err(format!(
                "セキュリティ保護のため、シンボリックリンク先へは上書き保存できません ({})",
                path.display()
            ));
        }
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("clipon");
    let pid = std::process::id();

    // O_CREAT | O_EXCL + mode(0o600) で作成瞬間から他ユーザー読み取り不可かつシンボリックリンク非追従を保証する。
    let mut created_tmp: Option<(PathBuf, std::fs::File)> = None;
    for _ in 0..32 {
        let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(file) => {
                created_tmp = Some((candidate, file));
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(format!(
                    "一時ファイルの安全な作成に失敗しました ({}): {err}",
                    candidate.display()
                ));
            }
        }
    }

    let (tmp_path, mut tmp_file) = created_tmp
        .ok_or_else(|| format!("一時ファイル名の確保に失敗しました ({})", parent.display()))?;

    let write_res = (|| -> Result<(), String> {
        tmp_file.write_all(content).map_err(|err| {
            format!(
                "一時ファイルの書き込みに失敗しました ({}): {err}",
                tmp_path.display()
            )
        })?;
        // umask 等の影響を受けないよう念のため 0600 を明示確定させる。
        tmp_file
            .set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|err| {
                format!(
                    "一時ファイルのパーミッション設定 (0600) に失敗しました ({}): {err}",
                    tmp_path.display()
                )
            })?;
        tmp_file.sync_all().map_err(|err| {
            format!(
                "一時ファイルのディスク同期に失敗しました ({}): {err}",
                tmp_path.display()
            )
        })?;
        Ok(())
    })();

    drop(tmp_file);

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "ファイルの原子的置換に失敗しました ({}): {err}",
            path.display()
        ));
    }
    Ok(())
}

/// シンボリックリンクを拒否し、最大バイト数上限付きで安全にファイルを読み込む。
/// ファイルが存在しない場合は `Ok(None)` を返す。
pub fn read_file_secure_limited(path: &Path, max_bytes: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read as _;

    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!(
                "ファイルのメタデータ取得に失敗しました ({}): {err}",
                path.display()
            ));
        }
    };

    if meta.file_type().is_symlink() {
        return Err(format!(
            "セキュリティ保護のため、シンボリックリンクからの読み込みを拒否しました ({})",
            path.display()
        ));
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "通常ファイルではないため読み込みを拒否しました ({})",
            path.display()
        ));
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "ファイルサイズが上限 ({max_bytes} bytes) を超過しているため読み込みを拒否しました ({})",
            path.display()
        ));
    }

    let file = std::fs::File::open(path).map_err(|err| {
        format!(
            "ファイルのオープンに失敗しました ({}): {err}",
            path.display()
        )
    })?;
    let mut buf = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|err| {
            format!(
                "ファイルの読み込みに失敗しました ({}): {err}",
                path.display()
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(format!(
            "読み込み中にファイルサイズが上限 ({max_bytes} bytes) を超過しました ({})",
            path.display()
        ));
    }

    Ok(Some(buf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn default_config_matches_spec() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.trigger.key, "Shift");
        assert_eq!(cfg.trigger.tap_count, 2);
        assert_eq!(cfg.trigger.interval_ms, 350);
        assert_eq!(cfg.history.max_items, 25);
        assert!(cfg.history.persist);
        assert!(cfg.paste.auto_paste);
        assert_eq!(cfg.paste.paste_key, "Ctrl+v");
        assert_eq!(cfg.media.file_mode, FileMode::Path);
        assert_eq!(cfg.media.image_mode, ImageMode::Image);
        assert_eq!(cfg.popup.pos_x, None);
        assert_eq!(cfg.popup.pos_y, None);
        assert_eq!(cfg.popup.settings_key, "F4");
        assert_eq!(cfg.popup.pin_key, "Space");
        assert_eq!(cfg.popup.pinned1_name, "定型句1");
        assert_eq!(cfg.popup.pinned2_name, "定型句2");
        assert_eq!(cfg.ui.language, UiLanguage::Ja);
    }

    #[test]
    fn roundtrip_toml_load_and_save() {
        let dir = TempDir::new().expect("TempDir作成");
        let path = dir.path().join("nested").join("config.toml");

        let missing = AppConfig::load_from_path(&path).expect("未存在時はデフォルトを返すべき");
        assert_eq!(missing, AppConfig::default());

        let mut custom = AppConfig::default();
        custom.trigger.key = "Control".to_string();
        custom.trigger.tap_count = 3;
        custom.trigger.interval_ms = 500;
        custom.history.max_items = 40;
        custom.history.persist = false;
        custom.paste.auto_paste = false;
        custom.paste.paste_key = "Shift+Insert".to_string();
        custom.media.file_mode = FileMode::File;
        custom.media.image_mode = ImageMode::Path;
        custom.popup.pos_x = Some(640);
        custom.popup.pos_y = Some(320);
        custom.popup.settings_key = "F2".to_string();
        custom.popup.pin_key = "Tab".to_string();
        custom.popup.pinned1_name = "仕事用".to_string();
        custom.popup.pinned2_name = "AIプロンプト".to_string();
        custom.ui.language = UiLanguage::En;

        custom.save_to_path(&path).expect("保存成功");
        let loaded = AppConfig::load_from_path(&path).expect("再読込成功");
        assert_eq!(loaded, custom);
    }

    #[test]
    fn sanitizes_invalid_bounds_on_load() {
        let dir = TempDir::new().expect("TempDir作成");
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            r#"
[trigger]
key = ""
tap_count = 0
interval_ms = 10

[history]
max_items = 0

[paste]
paste_key = "   "
"#,
        )
        .expect("異常値TOML書き込み");

        let loaded = AppConfig::load_from_path(&path).expect("読込成功");
        assert_eq!(loaded.trigger.key, "Shift");
        assert_eq!(loaded.trigger.tap_count, 1);
        assert_eq!(loaded.trigger.interval_ms, 80);
        assert_eq!(loaded.history.max_items, 1);
        assert_eq!(loaded.paste.paste_key, "Ctrl+v");

        // 上限クランプも確認する
        std::fs::write(
            &path,
            r#"
[trigger]
tap_count = 99
interval_ms = 99999

[history]
max_items = 5000
"#,
        )
        .expect("上限超過TOML書き込み");
        let loaded_upper = AppConfig::load_from_path(&path).expect("読込成功");
        assert_eq!(loaded_upper.trigger.tap_count, 3);
        assert_eq!(loaded_upper.trigger.interval_ms, 2000);
        assert_eq!(loaded_upper.history.max_items, 500);

        // ポップアップ内ショートカットの空文字・衝突キーが安全に正規化されること
        std::fs::write(
            &path,
            r#"
[popup]
settings_key = "   "
pin_key = "F4"
"#,
        )
        .expect("衝突TOML書き込み");
        let loaded_popup = AppConfig::load_from_path(&path).expect("読込成功");
        assert_eq!(loaded_popup.popup.settings_key, "F4");
        assert_eq!(
            loaded_popup.popup.pin_key, "Space",
            "settings_key と衝突した pin_key は自動分離されるべき"
        );

        // エイリアス同士の衝突（Insert / Ins）も自動分離されること
        std::fs::write(
            &path,
            r#"
[popup]
settings_key = "Insert"
pin_key = "Ins"
"#,
        )
        .expect("エイリアス衝突TOML書き込み");
        let loaded_alias = AppConfig::load_from_path(&path).expect("読込成功");
        assert_eq!(loaded_alias.popup.settings_key, "Insert");
        assert_eq!(loaded_alias.popup.pin_key, "Space");

        // 空文字や制御文字・VS16・欠落グリフ入りのグループ名および超過長が安全に正規化されること
        let abnormal_toml = concat!(
            "[popup]\n",
            "pinned1_name = \"   \\u21b5\\u2715 \"\n",
            "pinned2_name = \"\\U0001f5bc\\ufe0f\\u21b5\\u2715あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほ\"\n",
        );
        std::fs::write(&path, abnormal_toml).expect("グループ名異常値TOML書き込み");
        let loaded_names = AppConfig::load_from_path(&path).expect("読込成功");
        assert_eq!(loaded_names.popup.pinned1_name, "定型句1");
        assert!(!loaded_names.popup.pinned2_name.contains('\u{fe0f}'));
        assert!(!loaded_names.popup.pinned2_name.contains('\u{21b5}'));
        assert!(!loaded_names.popup.pinned2_name.contains('\u{2715}'));
        assert_eq!(loaded_names.popup.pinned2_name.chars().count(), MAX_GROUP_NAME_CHARS);
    }

    #[test]
    fn autostart_enable_and_disable_writes_and_removes_desktop_file() {
        let dir = TempDir::new().expect("TempDir作成");
        let desktop_path = dir.path().join("autostart").join("clipon.desktop");
        let exec_path = Path::new("/opt/my tools/clipon");

        assert!(!is_autostart_enabled_at(&desktop_path));

        set_autostart_at(&desktop_path, exec_path, true).expect("自動起動有効化");
        assert!(is_autostart_enabled_at(&desktop_path));

        let content = std::fs::read_to_string(&desktop_path).expect(".desktop読込");
        assert!(content.contains("[Desktop Entry]"));
        assert!(content.contains("Type=Application"));
        assert!(content.contains("Name=ClipOn"));
        assert!(content.contains("Exec=\"/opt/my tools/clipon\""));
        assert!(content.contains("X-GNOME-Autostart-enabled=true"));

        set_autostart_at(&desktop_path, exec_path, false).expect("自動起動無効化");
        assert!(!is_autostart_enabled_at(&desktop_path));
        assert!(!desktop_path.exists());

        // 既に存在しない状態で無効化しても Ok(()) を返すこと
        set_autostart_at(&desktop_path, exec_path, false).expect("冪等な無効化");
    }

    #[test]
    fn saved_config_file_permissions_are_strictly_0600() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("TempDir作成");
        let config_path = dir.path().join("clipon").join("config.toml");
        let cfg = AppConfig::default();
        cfg.save_to_path(&config_path).expect("設定保存成功");

        let mode = std::fs::metadata(&config_path)
            .expect("メタデータ取得成功")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "設定ファイルのパーミッションは所有者限定の 0600 であるべき (actual: {mode:04o})"
        );
        let dir_mode = std::fs::metadata(config_path.parent().expect("親ディレクトリ"))
            .expect("親ディレクトリメタデータ取得成功")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            dir_mode, 0o700,
            "設定ディレクトリのパーミッションは所有者限定の 0700 であるべき (actual: {dir_mode:04o})"
        );
    }

    #[test]
    fn secure_io_rejects_symlinks_and_oversized_files() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().expect("TempDir作成");
        let real_file = dir.path().join("real.txt");
        let link_file = dir.path().join("link.txt");
        std::fs::write(&real_file, b"original").expect("元ファイル作成");
        symlink(&real_file, &link_file).expect("シンボリックリンク作成");

        // シンボリックリンク先への書き込みは拒否されること
        let write_err = atomic_write_file_secure(&link_file, b"evil", false)
            .expect_err("シンボリックリンク上書きは拒否されるべき");
        assert!(write_err.contains("シンボリックリンク"));
        assert_eq!(
            std::fs::read(&real_file).expect("元ファイル確認"),
            b"original"
        );

        // シンボリックリンクからの読み込みは拒否されること
        let read_err = read_file_secure_limited(&link_file, 1024)
            .expect_err("シンボリックリンク読み込みは拒否されるべき");
        assert!(read_err.contains("シンボリックリンク"));

        // サイズ上限超過の読み込みは拒否されること
        let oversized = dir.path().join("oversized.bin");
        std::fs::write(&oversized, vec![b'A'; 128]).expect("テストファイル作成");
        let size_err = read_file_secure_limited(&oversized, 64)
            .expect_err("上限超過ファイル読み込みは拒否されるべき");
        assert!(size_err.contains("上限"));
    }
}
