//! クリップボード履歴のリングバッファおよびファイル・画像メディア管理モジュール。

use std::collections::HashSet;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{atomic_write_file_secure, read_file_secure_limited, UiLanguage};

/// 永続化ファイル（`history.toml` / `pinned.toml`）の最大読み込みバイト数（16 MiB）。
const MAX_PERSISTED_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// 通常履歴としてディスクへ永続化する単一テキストの最大バイト数（1 MiB）。
const MAX_PERSISTED_TEXT_BYTES: usize = 1024 * 1024;
/// キャッシュ画像 PNG の最大読み込みバイト数（32 MiB）。
const MAX_CACHED_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// FNV-1a 64-bit の初期オフセット基底。
const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit の素数乗数。
const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// コンテンツ種別ごとのドメイン分離タグ。
const HASH_TAG_TEXT: u8 = 0x01;
const HASH_TAG_FILE_PATHS: u8 = 0x02;
const HASH_TAG_IMAGE: u8 = 0x03;

/// クリップボード履歴アイテムのコンテンツ種別。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipContent {
    /// プレーンテキスト。
    Text(String),
    /// ローカルファイルパスのリスト。
    FilePaths(Vec<PathBuf>),
    /// PNG エンコード済み画像データと解像度。
    Image {
        /// PNG バイナリデータ。
        png_bytes: Vec<u8>,
        /// 画像の幅（ピクセル）。
        width: u32,
        /// 画像の高さ（ピクセル）。
        height: u32,
    },
}

/// 履歴内の単一エントリ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    /// 単調増加の一意 ID。
    pub id: u64,
    /// コンテンツの確定的 FNV-1a 64-bit ハッシュ値。
    pub hash: u64,
    /// クリップボードの中身。
    pub content: ClipContent,
}

impl ClipItem {
    /// UI 一覧向けの短縮表示ラベル（既定: 日本語）を生成する。
    pub fn display_label(&self, max_chars: usize) -> String {
        self.display_label_for_lang(max_chars, UiLanguage::Ja)
    }

    /// 指定された表示言語に応じた UI 一覧向けの短縮表示ラベルを生成する。
    pub fn display_label_for_lang(&self, max_chars: usize, lang: UiLanguage) -> String {
        let raw_label = match &self.content {
            ClipContent::Text(text) => text.replace("\r\n", " / ").replace(['\n', '\r'], " / "),
            ClipContent::FilePaths(paths) => {
                if let Some(first) = paths.first() {
                    let name = first
                        .file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_else(|| first.to_string_lossy());
                    if paths.len() == 1 {
                        format!("📄 {name}")
                    } else {
                        format!("📄 {name} (+{})", paths.len() - 1)
                    }
                } else {
                    match lang {
                        UiLanguage::Ja => "📄 (空)".to_string(),
                        UiLanguage::En => "📄 (empty)".to_string(),
                    }
                }
            }
            ClipContent::Image { width, height, .. } => match lang {
                UiLanguage::Ja => format!("🖼 [画像 {width}x{height}]"),
                UiLanguage::En => format!("🖼 [Image {width}x{height}]"),
            },
        };

        truncate_chars(&raw_label, max_chars)
    }

    /// コンテンツ種別ごとのドメインタグ付き確定的 FNV-1a 64-bit ハッシュを計算する。
    pub fn content_hash(content: &ClipContent) -> u64 {
        let mut h = FNV1A_OFFSET_BASIS;
        match content {
            ClipContent::Text(text) => {
                h = fnv1a_update(h, &[HASH_TAG_TEXT]);
                h = fnv1a_update(h, text.as_bytes());
            }
            ClipContent::FilePaths(paths) => {
                h = fnv1a_update(h, &[HASH_TAG_FILE_PATHS]);
                h = fnv1a_update(h, &(paths.len() as u64).to_le_bytes());
                for path in paths {
                    let raw = path.as_os_str().as_bytes();
                    h = fnv1a_update(h, &(raw.len() as u64).to_le_bytes());
                    h = fnv1a_update(h, raw);
                }
            }
            ClipContent::Image {
                png_bytes,
                width,
                height,
            } => {
                h = fnv1a_update(h, &[HASH_TAG_IMAGE]);
                h = fnv1a_update(h, &width.to_le_bytes());
                h = fnv1a_update(h, &height.to_le_bytes());
                h = fnv1a_update(h, png_bytes);
            }
        }
        h
    }
}

/// ピン留め定型句の所属グループ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinnedGroup {
    /// 定型句グループ1（既定: `Space`）。
    Group1,
    /// 定型句グループ2（既定: `Shift+Space`）。
    Group2,
}

/// `pinned.toml` 永続化用のシリアライズ構造体。
#[derive(Debug, Default, Serialize, Deserialize)]
struct PinnedFileFormat {
    #[serde(default)]
    items: Vec<PinnedRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    items_group2: Vec<PinnedRecord>,
}

/// `pinned.toml` 内の単一定型句レコード。
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum PinnedRecord {
    Text {
        text: String,
    },
    Files {
        uri_list: String,
    },
    Image {
        hash_hex: String,
        width: u32,
        height: u32,
    },
}

/// クリップボード履歴（リングバッファ）およびピン留め定型句リストを保持するストア。
#[derive(Debug, Clone)]
pub struct HistoryStore {
    items: Vec<ClipItem>,
    pinned_items: Vec<ClipItem>,
    pinned_group2_items: Vec<ClipItem>,
    max_items: usize,
    next_id: u64,
}

impl HistoryStore {
    /// 指定した最大件数で空の履歴ストアを生成する。
    pub fn new(max_items: usize) -> Self {
        Self {
            items: Vec::with_capacity(max_items.min(64)),
            pinned_items: Vec::new(),
            pinned_group2_items: Vec::new(),
            max_items,
            next_id: 1,
        }
    }

    /// 履歴を先頭へ追加する。空データは無視して `false`、重複時は既存要素を先頭へ昇格して `true` を返す。
    pub fn push(&mut self, content: ClipContent) -> bool {
        if self.max_items == 0 || is_empty_content(&content) {
            return false;
        }

        let hash = ClipItem::content_hash(&content);
        if let Some(existing_idx) = self
            .items
            .iter()
            .position(|item| item.hash == hash && item.content == content)
        {
            self.promote_to_front(existing_idx);
            return true;
        }

        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.items.insert(0, ClipItem { id, hash, content });
        self.items.truncate(self.max_items);
        true
    }

    /// 先頭（最新）から末尾（最古）の順で通常履歴スライスを返す。
    pub fn items(&self) -> &[ClipItem] {
        &self.items
    }

    /// ピン留めされた定型句グループ1のスライスを返す。
    pub fn pinned_items(&self) -> &[ClipItem] {
        &self.pinned_items
    }

    /// ピン留めされた定型句グループ2のスライスを返す。
    pub fn pinned_group2_items(&self) -> &[ClipItem] {
        &self.pinned_group2_items
    }

    /// 指定グループの定型句スライスを返す。
    pub fn pinned_items_in(&self, group: PinnedGroup) -> &[ClipItem] {
        match group {
            PinnedGroup::Group1 => &self.pinned_items,
            PinnedGroup::Group2 => &self.pinned_group2_items,
        }
    }

    /// 指定ハッシュのアイテムが属している定型句グループを返す（未固定時は `None`）。
    pub fn pinned_group_of_hash(&self, hash: u64) -> Option<PinnedGroup> {
        if self.pinned_items.iter().any(|item| item.hash == hash) {
            Some(PinnedGroup::Group1)
        } else if self
            .pinned_group2_items
            .iter()
            .any(|item| item.hash == hash)
        {
            Some(PinnedGroup::Group2)
        } else {
            None
        }
    }

    /// 指定アイテムを指定グループへ登録または移動する。
    ///
    /// 既に同一グループに存在する場合は追加せず `false` を返す。
    /// もう一方のグループに存在していた場合はそこから削除して指定グループへ移動し、二重所属を防止する。
    pub fn pin_content_to_group(&mut self, content: ClipContent, group: PinnedGroup) -> bool {
        if is_empty_content(&content) {
            return false;
        }
        let hash = ClipItem::content_hash(&content);
        let (target_list, other_list) = match group {
            PinnedGroup::Group1 => (&mut self.pinned_items, &mut self.pinned_group2_items),
            PinnedGroup::Group2 => (&mut self.pinned_group2_items, &mut self.pinned_items),
        };
        if target_list.iter().any(|item| item.hash == hash) {
            // 万一他方にも重複していた場合は除去して不変条件を維持する
            other_list.retain(|item| item.hash != hash);
            return false;
        }
        other_list.retain(|item| item.hash != hash);
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        target_list.push(ClipItem { id, hash, content });
        true
    }

    /// 指定グループに対するピン留め状態をトグルする。
    ///
    /// - 既に `group` に属している場合: 固定解除して `None` を返す。
    /// - 未固定または他グループに属している場合: `group` へ登録／移動して `Some(group)` を返す。
    pub fn toggle_pin_in_group(
        &mut self,
        content: ClipContent,
        group: PinnedGroup,
    ) -> Option<PinnedGroup> {
        let hash = ClipItem::content_hash(&content);
        if self.pinned_group_of_hash(hash) == Some(group) {
            self.unpin_by_hash(hash);
            None
        } else if self.pin_content_to_group(content, group) {
            Some(group)
        } else {
            None
        }
    }

    /// 指定ハッシュのアイテムがいずれかの定型句グループにピン留めされているか返す。
    pub fn is_pinned_hash(&self, hash: u64) -> bool {
        self.pinned_group_of_hash(hash).is_some()
    }

    /// 指定アイテムを定型句グループ1へ追加する（既に同一グループに存在する場合は追加せず `false` を返す）。
    pub fn pin_content(&mut self, content: ClipContent) -> bool {
        self.pin_content_to_group(content, PinnedGroup::Group1)
    }

    /// 指定ハッシュのアイテムを全定型句グループから解除（削除）する。削除された場合は `true` を返す。
    pub fn unpin_by_hash(&mut self, hash: u64) -> bool {
        let before1 = self.pinned_items.len();
        let before2 = self.pinned_group2_items.len();
        self.pinned_items.retain(|item| item.hash != hash);
        self.pinned_group2_items.retain(|item| item.hash != hash);
        self.pinned_items.len() != before1 || self.pinned_group2_items.len() != before2
    }

    /// 指定アイテムのピン留め状態をトグルする（いずれかに固定中なら解除して `false`、未固定ならグループ1へ追加して `true`）。
    pub fn toggle_pin(&mut self, content: ClipContent) -> bool {
        let hash = ClipItem::content_hash(&content);
        if self.unpin_by_hash(hash) {
            false
        } else {
            self.pin_content_to_group(content, PinnedGroup::Group1)
        }
    }

    /// 定型句リスト（グループ1・グループ2）を `pinned.toml`（画像は `cache_dir` 内の PNG）へ原子的に保存する。
    pub fn save_pinned_to_path(&self, path: &Path, cache_dir: &Path) -> Result<(), String> {
        let records1 = serialize_items_to_records(&self.pinned_items, cache_dir, false)?;
        let records2 = serialize_items_to_records(&self.pinned_group2_items, cache_dir, false)?;
        let payload = PinnedFileFormat {
            items: records1,
            items_group2: records2,
        };
        let serialized = toml::to_string_pretty(&payload)
            .map_err(|err| format!("定型句データの TOML シリアライズに失敗しました: {err}"))?;
        atomic_write_file_secure(path, serialized.as_bytes(), true)
    }

    /// `pinned.toml`（および画像キャッシュ）から定型句リスト（グループ1・グループ2）を読み込んで復元する。
    pub fn load_pinned_from_path(&mut self, path: &Path, cache_dir: &Path) -> Result<(), String> {
        let Some(bytes) = read_file_secure_limited(path, MAX_PERSISTED_FILE_BYTES)? else {
            return Ok(());
        };
        let raw = String::from_utf8(bytes).map_err(|err| {
            format!(
                "定型句ファイルの UTF-8 デコードに失敗しました ({}): {err}",
                path.display()
            )
        })?;

        let parsed: PinnedFileFormat = toml::from_str(&raw).map_err(|err| {
            format!(
                "定型句ファイル (TOML) の解析に失敗しました ({}): {err}",
                path.display()
            )
        })?;

        self.pinned_items.clear();
        self.pinned_group2_items.clear();
        for content in deserialize_records_to_contents(parsed.items, cache_dir) {
            self.pin_content_to_group(content, PinnedGroup::Group1);
        }
        for content in deserialize_records_to_contents(parsed.items_group2, cache_dir) {
            self.pin_content_to_group(content, PinnedGroup::Group2);
        }
        Ok(())
    }

    /// 通常履歴リストを `history.toml`（画像は `cache_dir` 内の PNG）へ原子的に保存する。
    ///
    /// セキュリティ保護のため、秘密鍵・APIトークン等の機密テキストおよび上限超過（1 MiB超）の
    /// テキストはディスク永続化対象から自動的にスキップする。
    pub fn save_history_to_path(&self, path: &Path, cache_dir: &Path) -> Result<(), String> {
        let limit = self.items.len().min(self.max_items);
        let records = serialize_items_to_records(&self.items[..limit], cache_dir, true)?;
        let payload = PinnedFileFormat {
            items: records,
            items_group2: Vec::new(),
        };
        let serialized = toml::to_string_pretty(&payload)
            .map_err(|err| format!("通常履歴データの TOML シリアライズに失敗しました: {err}"))?;
        atomic_write_file_secure(path, serialized.as_bytes(), true)
    }

    /// `history.toml`（および画像キャッシュ）から通常履歴リストを読み込んで復元する。
    ///
    /// 復元後も先頭（最新）から末尾（最古）の順序を維持し、`max_items` 件を超過する分は切り捨てる。
    pub fn load_history_from_path(&mut self, path: &Path, cache_dir: &Path) -> Result<(), String> {
        let Some(bytes) = read_file_secure_limited(path, MAX_PERSISTED_FILE_BYTES)? else {
            return Ok(());
        };
        let raw = String::from_utf8(bytes).map_err(|err| {
            format!(
                "通常履歴ファイルの UTF-8 デコードに失敗しました ({}): {err}",
                path.display()
            )
        })?;

        let parsed: PinnedFileFormat = toml::from_str(&raw).map_err(|err| {
            format!(
                "通常履歴ファイル (TOML) の解析に失敗しました ({}): {err}",
                path.display()
            )
        })?;

        self.items.clear();
        let contents = deserialize_records_to_contents(parsed.items, cache_dir);
        // 保存時は最新順（index 0 が最新）のため、逆順に push することで順序と重複排除・件数上限を維持する。
        for content in contents.into_iter().take(self.max_items).rev() {
            self.push(content);
        }
        Ok(())
    }

    /// 通常履歴ファイル（`history.toml`）を安全に削除する（シンボリックリンクは削除拒否）。
    pub fn delete_history_file(path: &Path) -> Result<(), String> {
        let meta = match std::fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => {
                return Err(format!(
                    "通常履歴ファイルのメタデータ取得に失敗しました ({}): {err}",
                    path.display()
                ));
            }
        };
        if meta.file_type().is_symlink() {
            return Err(format!(
                "セキュリティ保護のため、シンボリックリンクの削除を拒否しました ({})",
                path.display()
            ));
        }
        if !meta.file_type().is_file() {
            return Err(format!(
                "通常ファイルではないため削除を拒否しました ({})",
                path.display()
            ));
        }
        std::fs::remove_file(path).map_err(|err| {
            format!(
                "通常履歴ファイルの削除に失敗しました ({}): {err}",
                path.display()
            )
        })
    }

    /// 通常履歴および定型句のいずれからも参照されていない孤立 PNG 画像キャッシュを削除する。
    ///
    /// 履歴から押し出されたスクリーンショット等がディスク上に残留するのを防ぐ。
    pub fn gc_orphan_cached_images(&self, cache_dir: &Path) -> usize {
        let Ok(entries) = std::fs::read_dir(cache_dir) else {
            return 0;
        };

        let live_hashes: HashSet<u64> = self
            .items
            .iter()
            .chain(self.pinned_items.iter())
            .chain(self.pinned_group2_items.iter())
            .filter(|item| matches!(item.content, ClipContent::Image { .. }))
            .map(|item| item.hash)
            .collect();

        let mut removed = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(hex_part) = name
                .strip_prefix("clipon_img_")
                .and_then(|rest| rest.strip_suffix(".png"))
            else {
                continue;
            };
            if hex_part.len() != 16 {
                continue;
            }
            let Ok(hash) = u64::from_str_radix(hex_part, 16) else {
                continue;
            };
            if !live_hashes.contains(&hash) && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        removed
    }

    /// 現在の履歴件数を返す。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 履歴が空かどうかを返す。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 最大履歴件数を変更し、超過分を即座に切り詰める。
    pub fn set_max_items(&mut self, max_items: usize) {
        self.max_items = max_items;
        self.items.truncate(max_items);
    }

    /// 履歴をすべて消去する。
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// 指定インデックスの履歴エントリを取得する。
    pub fn get(&self, index: usize) -> Option<&ClipItem> {
        self.items.get(index)
    }

    /// 指定インデックスの履歴エントリを先頭へ移動し、その参照を返す。
    pub fn promote_to_front(&mut self, index: usize) -> Option<&ClipItem> {
        if index >= self.items.len() {
            return None;
        }
        if index > 0 {
            self.items[..=index].rotate_right(1);
        }
        self.items.first()
    }
}

/// 表示インデックスに対応するショートカット文字（0..9 -> `'1'..='9'`, 9..35 -> `'a'..='z'`）を返す。
pub fn shortcut_char_for_index(index: usize) -> Option<char> {
    match index {
        0..=8 => char::from_u32(('1' as u32) + index as u32),
        9..=34 => char::from_u32(('a' as u32) + (index - 9) as u32),
        _ => None,
    }
}

/// ショートカット文字を履歴インデックスへ逆引きする（大文字小文字を区別しない）。
pub fn index_for_shortcut_char(c: char) -> Option<usize> {
    match c {
        '1'..='9' => Some((c as usize) - ('1' as usize)),
        'a'..='z' => Some(9 + (c as usize) - ('a' as usize)),
        'A'..='Z' => Some(9 + (c as usize) - ('A' as usize)),
        _ => None,
    }
}

/// `text/uri-list` 形式の文字列からローカル `file://` パス一覧をデコードする。
pub fn parse_uri_list(raw: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in raw.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(after_scheme) = strip_file_scheme(line) else {
            continue;
        };

        let encoded_path = if after_scheme.starts_with('/') {
            after_scheme
        } else if after_scheme
            .get(..10)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("localhost/"))
        {
            &after_scheme[9..]
        } else {
            continue;
        };

        let decoded_bytes = percent_decode_bytes(encoded_path.as_bytes());
        paths.push(PathBuf::from(OsString::from_vec(decoded_bytes)));
    }
    paths
}

/// パス一覧を `text/uri-list` 形式（`file://` パーセントエンコード + `\r\n` 終端）へ変換する。
pub fn encode_uri_list(paths: &[PathBuf]) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    for path in paths {
        out.push_str("file://");
        for &b in path.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                let _ = write!(out, "%{b:02X}");
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// テキストに秘密鍵や主要クラウド・SaaSの API トークン等の機密情報が含まれているか判定する。
///
/// 通常履歴をディスクへ永続化する際の情報漏洩を防ぐためのヒューリスティックガード。
pub fn is_sensitive_text(text: &str) -> bool {
    // 1. PEM 形式の秘密鍵ヘッダ（SSH / TLS / PGP 等）
    if (text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----"))
        || text.contains("-----BEGIN PGP PRIVATE KEY BLOCK-----")
    {
        return true;
    }

    // 2. トークン単位（空白・引用符・`=`・`:`・`,` 等で分割）で主要シークレット形式を検査する
    for raw_token in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '=' | ':' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}')
    }) {
        let token = raw_token.trim();
        if token.len() < 16 {
            continue;
        }

        // GitHub PAT / OAuth / App トークン
        if let Some(rest) = token
            .strip_prefix("ghp_")
            .or_else(|| token.strip_prefix("gho_"))
            .or_else(|| token.strip_prefix("ghu_"))
            .or_else(|| token.strip_prefix("ghs_"))
            .or_else(|| token.strip_prefix("ghr_"))
            .or_else(|| token.strip_prefix("github_pat_"))
        {
            if rest.len() >= 20 && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return true;
            }
        }

        // OpenAI / Anthropic / Stripe 等のシークレットキー
        if let Some(rest) = token
            .strip_prefix("sk-proj-")
            .or_else(|| token.strip_prefix("sk-ant-"))
            .or_else(|| token.strip_prefix("sk_live_"))
            .or_else(|| token.strip_prefix("sk_test_"))
            .or_else(|| token.strip_prefix("rk_live_"))
            .or_else(|| token.strip_prefix("sk-"))
        {
            if rest.len() >= 20
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return true;
            }
        }

        // AWS アクセスキー ID (AKIA / ASIA + 16文字の大文字英数字)
        if token.len() == 20
            && (token.starts_with("AKIA") || token.starts_with("ASIA"))
            && token[4..]
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return true;
        }

        // Slack トークン
        if let Some(rest) = token
            .strip_prefix("xoxb-")
            .or_else(|| token.strip_prefix("xoxp-"))
            .or_else(|| token.strip_prefix("xoxa-"))
            .or_else(|| token.strip_prefix("xoxr-"))
            .or_else(|| token.strip_prefix("xoxs-"))
        {
            if rest.len() >= 12
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return true;
            }
        }

        // GitLab Personal Access Token
        if let Some(rest) = token.strip_prefix("glpat-") {
            if rest.len() >= 16
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return true;
            }
        }

        // Google API Key (AIza + 35文字)
        if let Some(rest) = token.strip_prefix("AIza") {
            if rest.len() == 35
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return true;
            }
        }

        // JWT (eyJ... で始まる 3 セグメント Base64URL)
        if token.starts_with("eyJ") && token.len() >= 36 {
            let mut parts = token.split('.');
            if let (Some(h), Some(p), Some(s), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            {
                let is_b64url = |seg: &str| {
                    !seg.is_empty()
                        && seg
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
                };
                if h.len() >= 10 && p.len() >= 10 && s.len() >= 10 && is_b64url(h) && is_b64url(p) && is_b64url(s) {
                    return true;
                }
            }
        }
    }

    false
}

/// 履歴アイテム列を永続化用レコードへ変換する。
/// `filter_sensitive_and_oversized` が `true` の場合、機密テキストと巨大テキストを除外する。
fn serialize_items_to_records(
    items: &[ClipItem],
    cache_dir: &Path,
    filter_sensitive_and_oversized: bool,
) -> Result<Vec<PinnedRecord>, String> {
    let mut records = Vec::with_capacity(items.len());
    for item in items {
        match &item.content {
            ClipContent::Text(text) => {
                if filter_sensitive_and_oversized
                    && (text.len() > MAX_PERSISTED_TEXT_BYTES || is_sensitive_text(text))
                {
                    continue;
                }
                records.push(PinnedRecord::Text { text: text.clone() });
            }
            ClipContent::FilePaths(paths) => {
                records.push(PinnedRecord::Files {
                    uri_list: encode_uri_list(paths),
                });
            }
            ClipContent::Image {
                png_bytes,
                width,
                height,
            } => {
                let _ = ensure_cached_image_path(cache_dir, item.hash, png_bytes)?;
                records.push(PinnedRecord::Image {
                    hash_hex: format!("{:016x}", item.hash),
                    width: *width,
                    height: *height,
                });
            }
        }
    }
    Ok(records)
}

/// 永続化レコード列を `ClipContent` 列へ復元する。
fn deserialize_records_to_contents(
    records: Vec<PinnedRecord>,
    cache_dir: &Path,
) -> Vec<ClipContent> {
    let mut out = Vec::with_capacity(records.len());
    for rec in records {
        match rec {
            PinnedRecord::Text { text } => {
                out.push(ClipContent::Text(text));
            }
            PinnedRecord::Files { uri_list } => {
                let paths = parse_uri_list(&uri_list);
                if !paths.is_empty() {
                    out.push(ClipContent::FilePaths(paths));
                }
            }
            PinnedRecord::Image {
                hash_hex,
                width,
                height,
            } => {
                let trimmed = hash_hex.trim();
                if trimmed.len() != 16 {
                    continue;
                }
                let Ok(hash) = u64::from_str_radix(trimmed, 16) else {
                    continue;
                };
                let img_path = cache_dir.join(format!("clipon_img_{hash:016x}.png"));
                if let Ok(Some(png_bytes)) =
                    read_file_secure_limited(&img_path, MAX_CACHED_IMAGE_BYTES)
                {
                    if !png_bytes.is_empty() {
                        out.push(ClipContent::Image {
                            png_bytes,
                            width,
                            height,
                        });
                    }
                }
            }
        }
    }
    out
}

/// 画像キャッシュディレクトリ (`0700`) 内に `clipon_img_{hash:016x}.png` (`0600`) を原子的に生成または再利用し、パスを返す。
pub fn ensure_cached_image_path(
    cache_dir: &Path,
    hash: u64,
    png_bytes: &[u8],
) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;

    if png_bytes.is_empty() {
        return Err("画像データが空のためキャッシュを作成できません".to_string());
    }

    let target_path = cache_dir.join(format!("clipon_img_{hash:016x}.png"));
    if let Ok(meta) = std::fs::symlink_metadata(&target_path) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "セキュリティ保護のため、シンボリックリンクの画像キャッシュは使用できません ({})",
                target_path.display()
            ));
        }
        if meta.file_type().is_file() {
            let _ = std::fs::set_permissions(cache_dir, std::fs::Permissions::from_mode(0o700));
            let _ = std::fs::set_permissions(&target_path, std::fs::Permissions::from_mode(0o600));
            return Ok(target_path);
        }
    }

    atomic_write_file_secure(&target_path, png_bytes, true)?;
    Ok(target_path)
}

/// コンテンツが履歴登録対象外の空データであるか判定する。
fn is_empty_content(content: &ClipContent) -> bool {
    match content {
        ClipContent::Text(text) => text.trim().is_empty(),
        ClipContent::FilePaths(paths) => paths.is_empty(),
        ClipContent::Image { png_bytes, .. } => png_bytes.is_empty(),
    }
}

/// FNV-1a 64-bit ハッシュにバイト列を追加する。
fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// UTF-8 文字境界を壊さずに最大 `max_chars` 文字へ切り詰め、超過時は末尾に `…` を付与する。
pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if max_chars == 1 {
        let mut chars = text.chars();
        return match (chars.next(), chars.next()) {
            (Some(_), Some(_)) => "…".to_string(),
            _ => text.to_string(),
        };
    }

    let mut cut_byte = text.len();
    for (count, (idx, _)) in text.char_indices().enumerate() {
        if count == max_chars - 1 {
            cut_byte = idx;
        } else if count == max_chars {
            let mut out = String::with_capacity(cut_byte + '…'.len_utf8());
            out.push_str(&text[..cut_byte]);
            out.push('…');
            return out;
        }
    }
    text.to_string()
}

/// URI 先頭の `file://` スキームを大文字小文字を区別せずに取り除く。
fn strip_file_scheme(uri: &str) -> Option<&str> {
    let prefix = uri.get(..7)?;
    if prefix.eq_ignore_ascii_case("file://") {
        Some(&uri[7..])
    } else {
        None
    }
}

/// `%XX` 形式のパーセントエンコードをバイト列へデコードする。
fn percent_decode_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// ASCII 16進文字1桁を 4-bit 数値へ変換する。
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn push_deduplicates_and_promotes_existing_item_to_front() {
        let mut store = HistoryStore::new(10);
        assert!(store.push(ClipContent::Text("A".to_string())));
        assert!(store.push(ClipContent::Text("B".to_string())));
        assert!(store.push(ClipContent::Text("A".to_string())));

        assert_eq!(store.len(), 2);
        assert_eq!(store.items()[0].content, ClipContent::Text("A".to_string()));
        assert_eq!(store.items()[1].content, ClipContent::Text("B".to_string()));
    }

    #[test]
    fn enforces_max_items_ring_buffer_and_resize() {
        let mut store = HistoryStore::new(3);
        store.push(ClipContent::Text("1".to_string()));
        store.push(ClipContent::Text("2".to_string()));
        store.push(ClipContent::Text("3".to_string()));
        store.push(ClipContent::Text("4".to_string()));

        assert_eq!(store.len(), 3);
        assert_eq!(store.items()[0].content, ClipContent::Text("4".to_string()));
        assert_eq!(store.items()[1].content, ClipContent::Text("3".to_string()));
        assert_eq!(store.items()[2].content, ClipContent::Text("2".to_string()));

        store.set_max_items(2);
        assert_eq!(store.len(), 2);
        assert_eq!(store.items()[0].content, ClipContent::Text("4".to_string()));
        assert_eq!(store.items()[1].content, ClipContent::Text("3".to_string()));
    }

    #[test]
    fn ignores_empty_or_whitespace_only_text() {
        let mut store = HistoryStore::new(10);
        assert!(!store.push(ClipContent::Text(String::new())));
        assert!(!store.push(ClipContent::Text("   \t\r\n  ".to_string())));
        assert!(!store.push(ClipContent::FilePaths(Vec::new())));
        assert!(!store.push(ClipContent::Image {
            png_bytes: Vec::new(),
            width: 10,
            height: 10,
        }));
        assert!(store.is_empty());

        assert!(store.push(ClipContent::Text("hello".to_string())));
        assert!(store.push(ClipContent::Text(
            "fn main() {\n    println!(\"ok\");\n}".to_string()
        )));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn parse_and_encode_uri_list_handles_japanese_and_spaces() {
        let raw = "file:///home/gen/my%20file/%E6%97%A5%E6%9C%AC%E8%AA%9E.txt\r\n\
                   #comment\r\n\
                   \r\n\
                   https://example.com/skip\r\n\
                   file://localhost/tmp/test%2B1.txt\r\n";

        let paths = parse_uri_list(raw);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/home/gen/my file/日本語.txt"),
                PathBuf::from("/tmp/test+1.txt"),
            ]
        );

        let encoded = encode_uri_list(&paths);
        assert_eq!(
            encoded,
            "file:///home/gen/my%20file/%E6%97%A5%E6%9C%AC%E8%AA%9E.txt\r\n\
             file:///tmp/test%2B1.txt\r\n"
        );
        assert_eq!(parse_uri_list(&encoded), paths);
    }

    #[test]
    fn display_label_formats_text_files_and_images() {
        let text_item = ClipItem {
            id: 1,
            hash: 1,
            content: ClipContent::Text("1行目\n2行目\r\nあいうえおかきくけこ".to_string()),
        };
        let label = text_item.display_label(14);
        assert!(label.contains(" / "));
        assert!(!label.contains('\u{fe0f}'));
        assert!(!label.contains('↵'));
        assert!(label.chars().count() <= 14);
        assert_eq!(label, "1行目 / 2行目 / あ…");

        let single_file = ClipItem {
            id: 2,
            hash: 2,
            content: ClipContent::FilePaths(vec![PathBuf::from("/home/gen/docs/name.txt")]),
        };
        assert_eq!(single_file.display_label(60), "📄 name.txt");

        let multi_files = ClipItem {
            id: 3,
            hash: 3,
            content: ClipContent::FilePaths(vec![
                PathBuf::from("/home/gen/docs/name.txt"),
                PathBuf::from("/home/gen/docs/other1.txt"),
                PathBuf::from("/home/gen/docs/other2.txt"),
            ]),
        };
        assert_eq!(multi_files.display_label(60), "📄 name.txt (+2)");

        let image_item = ClipItem {
            id: 4,
            hash: 4,
            content: ClipContent::Image {
                png_bytes: vec![0x89, b'P', b'N', b'G'],
                width: 1920,
                height: 1080,
            },
        };
        let ja_img = image_item.display_label(60);
        let en_img = image_item.display_label_for_lang(60, UiLanguage::En);
        assert_eq!(ja_img, "🖼 [画像 1920x1080]");
        assert_eq!(en_img, "🖼 [Image 1920x1080]");
        assert!(!ja_img.contains('\u{fe0f}'));
        assert!(!en_img.contains('\u{fe0f}'));
    }

    #[test]
    fn shortcut_mapping_covers_1_to_9_and_a_to_z() {
        assert_eq!(shortcut_char_for_index(0), Some('1'));
        assert_eq!(shortcut_char_for_index(8), Some('9'));
        assert_eq!(shortcut_char_for_index(9), Some('a'));
        assert_eq!(shortcut_char_for_index(34), Some('z'));
        assert_eq!(shortcut_char_for_index(35), None);

        assert_eq!(index_for_shortcut_char('1'), Some(0));
        assert_eq!(index_for_shortcut_char('9'), Some(8));
        assert_eq!(index_for_shortcut_char('a'), Some(9));
        assert_eq!(index_for_shortcut_char('A'), Some(9));
        assert_eq!(index_for_shortcut_char('z'), Some(34));
        assert_eq!(index_for_shortcut_char('Z'), Some(34));
        assert_eq!(index_for_shortcut_char('0'), None);
        assert_eq!(index_for_shortcut_char('!'), None);
    }

    #[test]
    fn ensure_cached_image_path_writes_png_file() {
        let dir = TempDir::new().expect("TempDir作成");
        let cache_dir = dir.path().join("images");
        let png_bytes = b"\x89PNG\r\n\x1a\ndummy".to_vec();
        let hash = ClipItem::content_hash(&ClipContent::Image {
            png_bytes: png_bytes.clone(),
            width: 64,
            height: 64,
        });

        let first =
            ensure_cached_image_path(&cache_dir, hash, &png_bytes).expect("キャッシュ生成成功");
        assert!(first.exists());
        assert_eq!(
            first.file_name().and_then(|n| n.to_str()),
            Some(format!("clipon_img_{hash:016x}.png").as_str())
        );
        assert_eq!(std::fs::read(&first).expect("PNG読込"), png_bytes);

        let second =
            ensure_cached_image_path(&cache_dir, hash, &png_bytes).expect("キャッシュ再利用成功");
        assert_eq!(first, second);
    }

    #[test]
    fn cached_image_and_dir_permissions_are_restricted() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("TempDir作成");
        let cache_dir = dir.path().join("private_cache");
        let png_bytes = b"\x89PNG\r\n\x1a\nsecret".to_vec();
        let path = ensure_cached_image_path(&cache_dir, 0x1234_5678, &png_bytes)
            .expect("キャッシュ生成成功");

        let dir_mode = std::fs::metadata(&cache_dir)
            .expect("キャッシュディレクトリのメタデータ取得")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            dir_mode, 0o700,
            "画像キャッシュディレクトリは所有者限定の 0700 であるべき (actual: {dir_mode:04o})"
        );

        let file_mode = std::fs::metadata(&path)
            .expect("キャッシュ画像のメタデータ取得")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            file_mode, 0o600,
            "画像キャッシュファイルは所有者限定の 0600 であるべき (actual: {file_mode:04o})"
        );
    }

    #[test]
    fn pinned_items_toggle_and_roundtrip_persistence() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("TempDir作成");
        let pinned_path = dir.path().join("clipon").join("pinned.toml");
        let cache_dir = dir.path().join("cache");

        let mut store = HistoryStore::new(5);
        let text_content = ClipContent::Text("定型句テスト\nよろしく".to_string());
        let file_content =
            ClipContent::FilePaths(vec![PathBuf::from("/home/gen/Projects/ClipOn/README.md")]);
        let img_content = ClipContent::Image {
            png_bytes: b"\x89PNG\r\n\x1a\npinned_img".to_vec(),
            width: 320,
            height: 240,
        };

        let text_hash = ClipItem::content_hash(&text_content);
        assert!(!store.is_pinned_hash(text_hash));

        // 1回目の toggle_pin でピン留め追加される
        assert!(store.toggle_pin(text_content.clone()));
        assert!(store.is_pinned_hash(text_hash));
        assert_eq!(store.pinned_items().len(), 1);

        // ファイル・画像もピン留め追加する
        assert!(store.pin_content(file_content.clone()));
        assert!(store.pin_content(img_content.clone()));
        assert_eq!(store.pinned_items().len(), 3);

        // 同一コンテンツの重複 pin_content は false を返し重複追加しない
        assert!(!store.pin_content(text_content.clone()));
        assert_eq!(store.pinned_items().len(), 3);

        // pinned.toml へ保存してパーミッション (0600) と復元を検証する
        store
            .save_pinned_to_path(&pinned_path, &cache_dir)
            .expect("定型句の保存成功");
        let mode = std::fs::metadata(&pinned_path)
            .expect("pinned.toml メタデータ")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        let mut loaded_store = HistoryStore::new(5);
        loaded_store
            .load_pinned_from_path(&pinned_path, &cache_dir)
            .expect("定型句の読込成功");
        assert_eq!(loaded_store.pinned_items().len(), 3);
        assert_eq!(loaded_store.pinned_items()[0].content, text_content);
        assert_eq!(loaded_store.pinned_items()[1].content, file_content);
        assert_eq!(loaded_store.pinned_items()[2].content, img_content);

        // 2回目の toggle_pin でピン留め解除される
        assert!(!loaded_store.toggle_pin(text_content));
        assert!(!loaded_store.is_pinned_hash(text_hash));
        assert_eq!(loaded_store.pinned_items().len(), 2);
    }

    #[test]
    fn history_roundtrip_persistence_preserves_order_and_respects_max_items() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().expect("TempDir作成");
        let history_path = dir.path().join("data").join("clipon").join("history.toml");
        let cache_dir = dir.path().join("cache");

        let mut store = HistoryStore::new(5);
        let item1 = ClipContent::Text("1番目のコピー".to_string());
        let item2 = ClipContent::FilePaths(vec![PathBuf::from("/tmp/sample.txt")]);
        let item3 = ClipContent::Image {
            png_bytes: b"\x89PNG\r\n\x1a\nhistory_img".to_vec(),
            width: 100,
            height: 50,
        };
        store.push(item1.clone());
        store.push(item2.clone());
        store.push(item3.clone());

        store
            .save_history_to_path(&history_path, &cache_dir)
            .expect("通常履歴の保存成功");

        // ディレクトリ 0700・ファイル 0600 を確認
        let file_mode = std::fs::metadata(&history_path)
            .expect("history.toml メタデータ")
            .permissions()
            .mode()
            & 0o777;
        let dir_mode = std::fs::metadata(history_path.parent().expect("親ディレクトリ"))
            .expect("親ディレクトリメタデータ")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
        assert_eq!(dir_mode, 0o700);

        // 最新順（item3 -> item2 -> item1）が保たれて復元されること
        let mut loaded = HistoryStore::new(5);
        loaded
            .load_history_from_path(&history_path, &cache_dir)
            .expect("通常履歴の読込成功");
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded.items()[0].content, item3);
        assert_eq!(loaded.items()[1].content, item2);
        assert_eq!(loaded.items()[2].content, item1);

        // max_items が小さい場合は最新の max_items 件だけ復元されること
        let mut small_loaded = HistoryStore::new(2);
        small_loaded
            .load_history_from_path(&history_path, &cache_dir)
            .expect("上限縮小時の読込成功");
        assert_eq!(small_loaded.len(), 2);
        assert_eq!(small_loaded.items()[0].content, item3);
        assert_eq!(small_loaded.items()[1].content, item2);
    }

    #[test]
    fn history_persistence_skips_sensitive_and_oversized_text() {
        let dir = TempDir::new().expect("TempDir作成");
        let history_path = dir.path().join("clipon").join("history.toml");
        let cache_dir = dir.path().join("cache");

        let mut store = HistoryStore::new(10);
        let safe_text = ClipContent::Text("こんにちは ClipOn".to_string());
        let github_token = ClipContent::Text(
            "export GITHUB_TOKEN=ghp_1234567890abcdef1234567890abcdef1234".to_string(),
        );
        let ssh_key = ClipContent::Text(
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabcdef\n-----END OPENSSH PRIVATE KEY-----"
                .to_string(),
        );
        let oversized = ClipContent::Text("x".repeat(MAX_PERSISTED_TEXT_BYTES + 10));

        store.push(safe_text.clone());
        store.push(github_token);
        store.push(ssh_key);
        store.push(oversized);
        assert_eq!(store.len(), 4, "メモリ上では4件保持される");

        store
            .save_history_to_path(&history_path, &cache_dir)
            .expect("保存成功");

        let mut loaded = HistoryStore::new(10);
        loaded
            .load_history_from_path(&history_path, &cache_dir)
            .expect("読込成功");
        assert_eq!(loaded.len(), 1, "機密テキストと巨大テキストは永続化されない");
        assert_eq!(loaded.items()[0].content, safe_text);
    }

    #[test]
    fn is_sensitive_text_detects_secrets_without_false_positives() {
        // 検出すべき機密パターン
        assert!(is_sensitive_text(
            "-----BEGIN RSA PRIVATE KEY-----\nMIIE..."
        ));
        assert!(is_sensitive_text(
            "ghp_abcdefghijklmnopqrstuvwxyz1234567890"
        ));
        assert!(is_sensitive_text(
            "sk-proj-abcdefghijklmnopqrstuvwxyz123456"
        ));
        assert!(is_sensitive_text("AWS_ACCESS_KEY_ID=AKIAIOSFODNN7EXAMPLE"));
        assert!(is_sensitive_text("xoxb-1234567890-1234567890-abcdefgh"));
        assert!(is_sensitive_text("glpat-abcdefghij1234567890"));
        assert!(is_sensitive_text(
            "AIzaSyDaGmWKa4JsXZ-HjGw7ISLn_3namBGewQe"
        ));
        assert!(is_sensitive_text(
            "Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"
        ));

        // 誤検知してはいけない通常テキスト
        assert!(!is_sensitive_text("おはようございます、旦那様！"));
        assert!(!is_sensitive_text("https://github.com/2423gen-stack/clipon"));
        assert!(!is_sensitive_text("cargo build --release"));
        assert!(!is_sensitive_text("sk-short"));
        assert!(!is_sensitive_text("AKIA123"));
    }

    #[test]
    fn gc_orphan_cached_images_removes_unreferenced_pngs_only() {
        let dir = TempDir::new().expect("TempDir作成");
        let cache_dir = dir.path().join("cache");

        let img_in_history = ClipContent::Image {
            png_bytes: b"\x89PNG\r\n\x1a\nin_history".to_vec(),
            width: 10,
            height: 10,
        };
        let img_in_pinned = ClipContent::Image {
            png_bytes: b"\x89PNG\r\n\x1a\nin_pinned".to_vec(),
            width: 20,
            height: 20,
        };
        let img_orphan_hash = 0xdead_beef_cafe_babe_u64;

        let mut store = HistoryStore::new(5);
        store.push(img_in_history.clone());
        store.pin_content(img_in_pinned.clone());

        let h_hist = ClipItem::content_hash(&img_in_history);
        let h_pin = ClipItem::content_hash(&img_in_pinned);

        let p_hist = ensure_cached_image_path(&cache_dir, h_hist, b"hist").expect("作成");
        let p_pin = ensure_cached_image_path(&cache_dir, h_pin, b"pin").expect("作成");
        let p_orphan = ensure_cached_image_path(&cache_dir, img_orphan_hash, b"old").expect("作成");
        let p_unrelated = cache_dir.join("notes.txt");
        std::fs::write(&p_unrelated, b"keep").expect("無関係ファイル作成");

        let removed = store.gc_orphan_cached_images(&cache_dir);
        assert_eq!(removed, 1);
        assert!(p_hist.exists(), "通常履歴が参照する画像は保持");
        assert!(p_pin.exists(), "定型句が参照する画像は保持");
        assert!(!p_orphan.exists(), "孤立キャッシュ画像は削除される");
        assert!(p_unrelated.exists(), "命名規則外のファイルは触らない");
    }

    #[test]
    fn delete_history_file_removes_regular_file_and_rejects_symlink() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new().expect("TempDir作成");
        let real = dir.path().join("history.toml");
        let link = dir.path().join("history_link.toml");
        std::fs::write(&real, b"items = []").expect("ファイル作成");
        symlink(&real, &link).expect("シンボリックリンク作成");

        assert!(HistoryStore::delete_history_file(&link).is_err());
        assert!(real.exists());

        HistoryStore::delete_history_file(&real).expect("通常ファイル削除成功");
        assert!(!real.exists());
        // 冪等性: 存在しないファイルを再削除しても Ok
        HistoryStore::delete_history_file(&real).expect("未存在削除もOk");
    }

    #[test]
    fn pinned_two_groups_move_toggle_persist_and_protect_gc() {
        let dir = TempDir::new().expect("TempDir作成");
        let pinned_path = dir.path().join("clipon").join("pinned.toml");
        let cache_dir = dir.path().join("cache");

        let mut store = HistoryStore::new(5);
        let item_a = ClipContent::Text("定型句A".to_string());
        let item_b = ClipContent::Text("定型句B".to_string());
        let img_g2 = ClipContent::Image {
            png_bytes: b"\x89PNG\r\n\x1a\ngroup2_img".to_vec(),
            width: 64,
            height: 64,
        };
        let hash_a = ClipItem::content_hash(&item_a);
        let hash_b = ClipItem::content_hash(&item_b);
        let hash_img = ClipItem::content_hash(&img_g2);

        // 未固定状態
        assert_eq!(store.pinned_group_of_hash(hash_a), None);

        // Group1 へトグル登録
        assert_eq!(
            store.toggle_pin_in_group(item_a.clone(), PinnedGroup::Group1),
            Some(PinnedGroup::Group1)
        );
        assert_eq!(store.pinned_group_of_hash(hash_a), Some(PinnedGroup::Group1));
        assert!(store.is_pinned_hash(hash_a));
        assert_eq!(store.pinned_items_in(PinnedGroup::Group1).len(), 1);
        assert_eq!(store.pinned_items_in(PinnedGroup::Group2).len(), 0);

        // Group1 のアイテムに対して Group2 でトグルすると、Group1 から削除され Group2 へ移動（二重所属ゼロ）
        assert_eq!(
            store.toggle_pin_in_group(item_a.clone(), PinnedGroup::Group2),
            Some(PinnedGroup::Group2)
        );
        assert_eq!(store.pinned_group_of_hash(hash_a), Some(PinnedGroup::Group2));
        assert_eq!(store.pinned_items_in(PinnedGroup::Group1).len(), 0);
        assert_eq!(store.pinned_items_in(PinnedGroup::Group2).len(), 1);

        // Group2 のアイテムに対して再度 Group2 でトグルすると解除される
        assert_eq!(
            store.toggle_pin_in_group(item_a.clone(), PinnedGroup::Group2),
            None
        );
        assert_eq!(store.pinned_group_of_hash(hash_a), None);
        assert!(!store.is_pinned_hash(hash_a));

        // Group1 に item_b、Group2 に item_a と img_g2 を登録して保存・復元
        assert!(store.pin_content_to_group(item_b.clone(), PinnedGroup::Group1));
        assert!(store.pin_content_to_group(item_a.clone(), PinnedGroup::Group2));
        assert!(store.pin_content_to_group(img_g2.clone(), PinnedGroup::Group2));

        store
            .save_pinned_to_path(&pinned_path, &cache_dir)
            .expect("2グループ保存成功");

        // 孤立画像 GC が Group2 の画像を誤って削除しないこと
        let orphan_path =
            ensure_cached_image_path(&cache_dir, 0x1111_2222_3333_4444, b"orphan").expect("作成");
        let g2_img_path = cache_dir.join(format!("clipon_img_{hash_img:016x}.png"));
        assert!(g2_img_path.exists());
        assert_eq!(store.gc_orphan_cached_images(&cache_dir), 1);
        assert!(g2_img_path.exists(), "定型句2の画像キャッシュは保護されるべき");
        assert!(!orphan_path.exists());

        let mut loaded = HistoryStore::new(5);
        loaded
            .load_pinned_from_path(&pinned_path, &cache_dir)
            .expect("2グループ読込成功");
        assert_eq!(loaded.pinned_group_of_hash(hash_b), Some(PinnedGroup::Group1));
        assert_eq!(loaded.pinned_group_of_hash(hash_a), Some(PinnedGroup::Group2));
        assert_eq!(loaded.pinned_group_of_hash(hash_img), Some(PinnedGroup::Group2));

        // 既存の旧形式 pinned.toml（items のみ、items_group2 なし）との後方互換確認
        let legacy_path = dir.path().join("legacy_pinned.toml");
        std::fs::write(
            &legacy_path,
            "[[items]]\nkind = \"text\"\ntext = \"旧定型句\"\n",
        )
        .expect("旧形式書き込み");
        let mut legacy_loaded = HistoryStore::new(5);
        legacy_loaded
            .load_pinned_from_path(&legacy_path, &cache_dir)
            .expect("旧形式読込成功");
        assert_eq!(legacy_loaded.pinned_items().len(), 1);
        assert_eq!(legacy_loaded.pinned_group2_items().len(), 0);

        // 通常履歴 history.toml には items_group2 がシリアライズされないこと
        let history_path = dir.path().join("clipon").join("history.toml");
        store.push(ClipContent::Text("通常履歴テキスト".to_string()));
        store
            .save_history_to_path(&history_path, &cache_dir)
            .expect("通常履歴保存成功");
        let raw_history = std::fs::read_to_string(&history_path).expect("history.toml読込");
        assert!(!raw_history.contains("items_group2"));

        // Group1 が空かつ Group2 のみに要素がある状態でも往復保存できること
        let mut g2_only = HistoryStore::new(5);
        assert!(g2_only.pin_content_to_group(item_a.clone(), PinnedGroup::Group2));
        let g2_only_path = dir.path().join("g2_only.toml");
        g2_only
            .save_pinned_to_path(&g2_only_path, &cache_dir)
            .expect("Group2単独保存成功");
        let mut g2_only_loaded = HistoryStore::new(5);
        g2_only_loaded
            .load_pinned_from_path(&g2_only_path, &cache_dir)
            .expect("Group2単独読込成功");
        assert_eq!(g2_only_loaded.pinned_items().len(), 0);
        assert_eq!(g2_only_loaded.pinned_group2_items().len(), 1);

        // 手動編集等で items と items_group2 の両方に同一アイテムが書かれていた場合も二重所属せず Group2 へ正規化されること
        let dup_path = dir.path().join("dup_pinned.toml");
        std::fs::write(
            &dup_path,
            "[[items]]\nkind = \"text\"\ntext = \"重複アイテム\"\n\n[[items_group2]]\nkind = \"text\"\ntext = \"重複アイテム\"\n",
        )
        .expect("重複TOML書き込み");
        let mut dup_loaded = HistoryStore::new(5);
        dup_loaded
            .load_pinned_from_path(&dup_path, &cache_dir)
            .expect("重複TOML読込成功");
        assert_eq!(dup_loaded.pinned_items().len(), 0);
        assert_eq!(dup_loaded.pinned_group2_items().len(), 1);
    }
}
