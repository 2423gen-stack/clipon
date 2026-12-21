//! evdev および X11 フォールバックによるグローバルキー監視モジュール。

use crate::config::TriggerConfig;
use crate::trigger::{TriggerDetector, TriggerKey, TriggerSpec};
use evdev::{Device, EventSummary, KeyCode};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use x11rb::protocol::xproto::ConnectionExt as _;

/// 自己出力ループを防ぐため監視対象から除外する仮想キーボード名。
const VIRTUAL_KEYBOARD_NAME: &str = "clipon-virtual-keyboard";

/// Linux のデバイス切断エラー番号 (`ENODEV`)。
const ERRNO_ENODEV: i32 = 19;

/// evdev ポーリング待機時間（ミリ秒）。
const EVDEV_IDLE_SLEEP_MS: u64 = 8;

/// X11 `query_keymap` ポーリング間隔（ミリ秒）。
const X11_POLL_INTERVAL_MS: u64 = 12;

/// X11 接続不可時の待機時間（ミリ秒）。
const NO_BACKEND_IDLE_SLEEP_MS: u64 = 50;

/// 通常キーの evdev [`KeyCode`] と正規化キー名の対応表。
const EVDEV_KEY_NAME_TABLE: &[(KeyCode, &str)] = &[
    (KeyCode::KEY_A, "a"),
    (KeyCode::KEY_B, "b"),
    (KeyCode::KEY_C, "c"),
    (KeyCode::KEY_D, "d"),
    (KeyCode::KEY_E, "e"),
    (KeyCode::KEY_F, "f"),
    (KeyCode::KEY_G, "g"),
    (KeyCode::KEY_H, "h"),
    (KeyCode::KEY_I, "i"),
    (KeyCode::KEY_J, "j"),
    (KeyCode::KEY_K, "k"),
    (KeyCode::KEY_L, "l"),
    (KeyCode::KEY_M, "m"),
    (KeyCode::KEY_N, "n"),
    (KeyCode::KEY_O, "o"),
    (KeyCode::KEY_P, "p"),
    (KeyCode::KEY_Q, "q"),
    (KeyCode::KEY_R, "r"),
    (KeyCode::KEY_S, "s"),
    (KeyCode::KEY_T, "t"),
    (KeyCode::KEY_U, "u"),
    (KeyCode::KEY_V, "v"),
    (KeyCode::KEY_W, "w"),
    (KeyCode::KEY_X, "x"),
    (KeyCode::KEY_Y, "y"),
    (KeyCode::KEY_Z, "z"),
    (KeyCode::KEY_0, "0"),
    (KeyCode::KEY_1, "1"),
    (KeyCode::KEY_2, "2"),
    (KeyCode::KEY_3, "3"),
    (KeyCode::KEY_4, "4"),
    (KeyCode::KEY_5, "5"),
    (KeyCode::KEY_6, "6"),
    (KeyCode::KEY_7, "7"),
    (KeyCode::KEY_8, "8"),
    (KeyCode::KEY_9, "9"),
    (KeyCode::KEY_F1, "f1"),
    (KeyCode::KEY_F2, "f2"),
    (KeyCode::KEY_F3, "f3"),
    (KeyCode::KEY_F4, "f4"),
    (KeyCode::KEY_F5, "f5"),
    (KeyCode::KEY_F6, "f6"),
    (KeyCode::KEY_F7, "f7"),
    (KeyCode::KEY_F8, "f8"),
    (KeyCode::KEY_F9, "f9"),
    (KeyCode::KEY_F10, "f10"),
    (KeyCode::KEY_F11, "f11"),
    (KeyCode::KEY_F12, "f12"),
    (KeyCode::KEY_ESC, "escape"),
    (KeyCode::KEY_SPACE, "space"),
    (KeyCode::KEY_TAB, "tab"),
    (KeyCode::KEY_ENTER, "enter"),
    (KeyCode::KEY_KPENTER, "enter"),
    (KeyCode::KEY_BACKSPACE, "backspace"),
    (KeyCode::KEY_CAPSLOCK, "capslock"),
    (KeyCode::KEY_INSERT, "insert"),
    (KeyCode::KEY_DELETE, "delete"),
    (KeyCode::KEY_HOME, "home"),
    (KeyCode::KEY_END, "end"),
    (KeyCode::KEY_PAGEUP, "pageup"),
    (KeyCode::KEY_PAGEDOWN, "pagedown"),
    (KeyCode::KEY_UP, "up"),
    (KeyCode::KEY_DOWN, "down"),
    (KeyCode::KEY_LEFT, "left"),
    (KeyCode::KEY_RIGHT, "right"),
    (KeyCode::KEY_PAUSE, "pause"),
    (KeyCode::KEY_SCROLLLOCK, "scrolllock"),
    (KeyCode::KEY_SYSRQ, "print"),
    (KeyCode::KEY_MINUS, "minus"),
    (KeyCode::KEY_EQUAL, "equal"),
    (KeyCode::KEY_GRAVE, "grave"),
    (KeyCode::KEY_LEFTBRACE, "leftbrace"),
    (KeyCode::KEY_RIGHTBRACE, "rightbrace"),
    (KeyCode::KEY_BACKSLASH, "backslash"),
    (KeyCode::KEY_SEMICOLON, "semicolon"),
    (KeyCode::KEY_APOSTROPHE, "apostrophe"),
    (KeyCode::KEY_COMMA, "comma"),
    (KeyCode::KEY_DOT, "dot"),
    (KeyCode::KEY_SLASH, "slash"),
    (KeyCode::KEY_ZENKAKUHANKAKU, "zenkakuhankaku"),
    (KeyCode::KEY_HENKAN, "henkan"),
    (KeyCode::KEY_MUHENKAN, "muhenkan"),
];

/// キー監視バックエンドの稼働状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyHookBackend {
    /// `/dev/input/event*` を直接監視する evdev バックエンド。
    Evdev {
        /// 監視対象として開けたキーボードデバイスの台数。
        device_count: usize,
    },
    /// X11 `query_keymap` ポーリングによるフォールバックバックエンド。
    X11Fallback,
}

/// evdev の [`KeyCode`] を [`TriggerKey`] へ変換する。
pub fn evdev_keycode_to_trigger_key(code: KeyCode) -> Option<TriggerKey> {
    match code {
        KeyCode::KEY_LEFTSHIFT | KeyCode::KEY_RIGHTSHIFT => Some(TriggerKey::Shift),
        KeyCode::KEY_LEFTCTRL | KeyCode::KEY_RIGHTCTRL => Some(TriggerKey::Control),
        KeyCode::KEY_LEFTALT | KeyCode::KEY_RIGHTALT => Some(TriggerKey::Alt),
        KeyCode::KEY_LEFTMETA | KeyCode::KEY_RIGHTMETA => Some(TriggerKey::Super),
        _ => EVDEV_KEY_NAME_TABLE
            .iter()
            .find(|(entry_code, _)| *entry_code == code)
            .map(|(_, name)| TriggerKey::Key((*name).to_string())),
    }
}

/// X11/XKB のモディファイアマッピング（`ctrl:swapcaps` 等）を考慮して evdev [`KeyCode`] を [`TriggerKey`] へ変換する。
pub fn evdev_keycode_to_trigger_key_with_map(
    code: KeyCode,
    mod_map: Option<&crate::paste::ActiveModifierMap>,
) -> Option<TriggerKey> {
    if let Some(map) = mod_map {
        if map.control.contains(&code) && !map.lock.contains(&code) {
            return Some(TriggerKey::Control);
        }
        if map.lock.contains(&code) {
            return Some(TriggerKey::Key("capslock".to_string()));
        }
        if map.shift.contains(&code) {
            return Some(TriggerKey::Shift);
        }
        if map.alt.contains(&code) {
            return Some(TriggerKey::Alt);
        }
        if map.super_mod.contains(&code) {
            return Some(TriggerKey::Super);
        }
    }
    evdev_keycode_to_trigger_key(code)
}

/// X11 キーコードを Linux 標準の `evdev + 8` オフセットで [`TriggerKey`] へ変換する。
pub fn x11_keycode_to_trigger_key(keycode: u8) -> Option<TriggerKey> {
    let evdev_code = keycode.checked_sub(8)?;
    evdev_keycode_to_trigger_key(KeyCode::new(u16::from(evdev_code)))
}

/// 監視スレッドと制御ハンドル間で共有する状態。
struct HookSharedState {
    spec: TriggerSpec,
    detector: TriggerDetector,
    capture_tx: Option<Sender<TriggerKey>>,
}

impl HookSharedState {
    /// 初期設定から共有状態を構築する。
    fn new(cfg: &TriggerConfig) -> Self {
        let spec = TriggerSpec::from_config(cfg);
        let detector = TriggerDetector::new(spec.clone());
        Self {
            spec,
            detector,
            capture_tx: None,
        }
    }

    /// 受信した単一のキーイベントを処理し、トリガー発火時に `true` を返す。
    fn process_event(&mut self, key: TriggerKey, pressed: bool, now_ms: u64) -> bool {
        if self.capture_tx.is_some() {
            if pressed {
                if let Some(tx) = self.capture_tx.take() {
                    let _ = tx.send(key);
                }
                self.detector.update_spec(self.spec.clone());
            }
            return false;
        }
        self.detector.on_key_event(&key, pressed, now_ms)
    }
}

/// バックグラウンドで動作するグローバルキー監視スレッドの制御ハンドル。
pub struct KeyHookHandle {
    backend: Arc<Mutex<KeyHookBackend>>,
    shared: Arc<Mutex<HookSharedState>>,
    stop_flag: Arc<AtomicBool>,
    reload_flag: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl KeyHookHandle {
    /// 指定された初期設定とコールバックでキー監視スレッドを起動する。
    pub fn spawn(initial_config: TriggerConfig, on_trigger: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(HookSharedState::new(&initial_config)));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let reload_flag = Arc::new(AtomicBool::new(false));
        let backend_state = Arc::new(Mutex::new(KeyHookBackend::X11Fallback));

        let (init_tx, init_rx) = mpsc::sync_channel(1);
        let worker_shared = Arc::clone(&shared);
        let worker_stop = Arc::clone(&stop_flag);
        let worker_reload = Arc::clone(&reload_flag);
        let worker_backend = Arc::clone(&backend_state);

        let handle = thread::spawn(move || {
            let started_at = Instant::now();
            let mut init_tx = Some(init_tx);

            while !worker_stop.load(Ordering::Acquire) {
                worker_reload.store(false, Ordering::Release);
                // デバイス収集前にスナップショットを取ることで、収集直後の後挿しデバイス取りこぼしを防ぐ。
                let seen_paths = list_evdev_event_paths();
                let devices = collect_keyboard_devices();
                let next_backend = if devices.is_empty() {
                    KeyHookBackend::X11Fallback
                } else {
                    KeyHookBackend::Evdev {
                        device_count: devices.len(),
                    }
                };

                if let Ok(mut guard) = worker_backend.lock() {
                    *guard = next_backend;
                }
                if let Some(tx) = init_tx.take() {
                    let _ = tx.send(next_backend);
                }

                match next_backend {
                    KeyHookBackend::Evdev { .. } => {
                        run_evdev_loop(
                            devices,
                            seen_paths,
                            &worker_shared,
                            &worker_stop,
                            &worker_reload,
                            started_at,
                            &on_trigger,
                        );
                    }
                    KeyHookBackend::X11Fallback => {
                        run_x11_fallback_loop(
                            &worker_shared,
                            &worker_stop,
                            &worker_reload,
                            started_at,
                            &on_trigger,
                        );
                    }
                }
            }
        });

        let _ = init_rx.recv();

        Self {
            backend: backend_state,
            shared,
            stop_flag,
            reload_flag,
            worker: Mutex::new(Some(handle)),
        }
    }

    /// 監視中のトリガー設定を動的に更新する。
    pub fn update_config(&self, cfg: TriggerConfig) {
        if let Ok(mut guard) = self.shared.lock() {
            let new_spec = TriggerSpec::from_config(&cfg);
            guard.spec = new_spec.clone();
            guard.detector.update_spec(new_spec);
        }
    }

    /// 入力デバイスの再走査を要求し、権限付与直後の evdev 昇格を即時反映する。
    pub fn reload_devices(&self) {
        self.reload_flag.store(true, Ordering::Release);
    }

    /// 現在使用中のキー監視バックエンド状態を返す。
    pub fn backend_status(&self) -> KeyHookBackend {
        self.backend
            .lock()
            .map(|guard| *guard)
            .unwrap_or(KeyHookBackend::X11Fallback)
    }

    /// 設定画面のキー録音モードを開始し、次に押下されたキーを 1 回だけ送信する。
    pub fn start_capture(&self, tx: Sender<TriggerKey>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.capture_tx = Some(tx);
        }
    }

    /// キー録音モードを停止し、通常のトリガー検知を再開する。
    pub fn stop_capture(&self) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.capture_tx = None;
            let spec = guard.spec.clone();
            guard.detector.update_spec(spec);
        }
    }

    /// キー監視スレッドへ終了を通知して待機する。
    pub fn shutdown(&self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for KeyHookHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 自己出力ループ回避用にデバイス名を検査し、監視除外対象なら `true` を返す。
fn is_ignored_virtual_device(name: Option<&str>) -> bool {
    name == Some(VIRTUAL_KEYBOARD_NAME)
}

/// `/dev/input/event<数字>` 命名形式の実ファイルパス一覧をソート済みで返す。
fn list_evdev_event_paths() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return Vec::new();
    };

    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.strip_prefix("event")
                        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
                })
        })
        .collect();
    paths.sort();
    paths
}

/// ホットプラグ検出用: 現在のパス一覧に前回未確認の新規 `event*` デバイスが含まれるか判定する。
fn has_new_evdev_path(seen: &[PathBuf], current: &[PathBuf]) -> bool {
    current.iter().any(|path| !seen.contains(path))
}

/// `/dev/input/event*` から読み取り可能なキーボードデバイスを収集する。
fn collect_keyboard_devices() -> Vec<Device> {
    let paths = list_evdev_event_paths();

    let mut devices = Vec::new();
    for path in paths {
        let Ok(device) = Device::open(&path) else {
            continue;
        };
        if is_ignored_virtual_device(device.name()) {
            continue;
        }
        let is_keyboard = device.supported_keys().is_some_and(|keys| {
            keys.contains(KeyCode::KEY_A) && keys.contains(KeyCode::KEY_LEFTSHIFT)
        });
        if !is_keyboard {
            continue;
        }
        if device.set_nonblocking(true).is_err() {
            continue;
        }
        devices.push(device);
    }
    devices
}

/// 共有状態をロックして単一キーイベントを処理し、必要ならトリガーコールバックを実行する。
fn dispatch_key_event(
    shared: &Arc<Mutex<HookSharedState>>,
    key: TriggerKey,
    pressed: bool,
    started_at: Instant,
    on_trigger: &(dyn Fn() + Send),
) {
    let now_ms = started_at.elapsed().as_millis() as u64;
    let fired = match shared.lock() {
        Ok(mut guard) => guard.process_event(key, pressed, now_ms),
        Err(_) => false,
    };
    if fired {
        on_trigger();
    }
}

/// evdev バックエンドのノンブロッキングポーリングループを実行する。
fn run_evdev_loop(
    mut devices: Vec<Device>,
    seen_paths: Vec<PathBuf>,
    shared: &Arc<Mutex<HookSharedState>>,
    stop_flag: &AtomicBool,
    reload_flag: &AtomicBool,
    started_at: Instant,
    on_trigger: &(dyn Fn() + Send),
) {
    const MOD_MAP_REFRESH_INTERVAL: Duration = Duration::from_secs(3);
    let mut mod_map = crate::paste::ActiveModifierMap::query_x11();
    let mut last_map_refresh = Instant::now();

    while !stop_flag.load(Ordering::Acquire) && !reload_flag.load(Ordering::Acquire) {
        if last_map_refresh.elapsed() >= MOD_MAP_REFRESH_INTERVAL {
            if let Some(fresh) = crate::paste::ActiveModifierMap::query_x11() {
                mod_map = Some(fresh);
            }
            // USB キーボードの後挿し（ホットプラグ）を検出したら即座に再収集ループへ戻る。
            let current_paths = list_evdev_event_paths();
            if has_new_evdev_path(&seen_paths, &current_paths) {
                break;
            }
            last_map_refresh = Instant::now();
        }

        let mut had_events = false;
        let mut disconnected = Vec::new();

        for (idx, device) in devices.iter_mut().enumerate() {
            match device.fetch_events() {
                Ok(events) => {
                    for event in events {
                        had_events = true;
                        if let EventSummary::Key(_, code, value) = event.destructure() {
                            let pressed = match value {
                                1 => true,
                                0 => false,
                                // value == 2 のキーリピート等は無視する
                                _ => continue,
                            };
                            if let Some(key) =
                                evdev_keycode_to_trigger_key_with_map(code, mod_map.as_ref())
                            {
                                dispatch_key_event(shared, key, pressed, started_at, on_trigger);
                            }
                        }
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
                Err(err) if err.raw_os_error() == Some(ERRNO_ENODEV) => {
                    disconnected.push(idx);
                }
                Err(_) => {}
            }
        }

        for idx in disconnected.into_iter().rev() {
            devices.remove(idx);
        }

        // 全キーボードが切断された場合は外付けキーボード再接続等のためデバイス再収集へ戻る。
        if devices.is_empty() {
            break;
        }

        if !had_events {
            thread::sleep(Duration::from_millis(EVDEV_IDLE_SLEEP_MS));
        }
    }
}

/// 前回と今回の X11 キーマップビットマスク（32 バイト）の差分から `(keycode, pressed)` 列を抽出する。
fn diff_x11_keymap(prev: &[u8; 32], curr: &[u8; 32]) -> Vec<(u8, bool)> {
    let mut edges = Vec::new();
    for byte_idx in 0..32 {
        let diff = prev[byte_idx] ^ curr[byte_idx];
        if diff == 0 {
            continue;
        }
        for bit in 0..8 {
            if (diff & (1 << bit)) != 0 {
                let keycode = (byte_idx * 8 + bit) as u8;
                let pressed = (curr[byte_idx] & (1 << bit)) != 0;
                edges.push((keycode, pressed));
            }
        }
    }
    edges
}

/// X11 `query_keymap` ポーリングによるフォールバックループを実行する（1.5 秒毎に evdev 権限獲得を再確認する）。
fn run_x11_fallback_loop(
    shared: &Arc<Mutex<HookSharedState>>,
    stop_flag: &AtomicBool,
    reload_flag: &AtomicBool,
    started_at: Instant,
    on_trigger: &(dyn Fn() + Send),
) {
    const RESCAN_INTERVAL: Duration = Duration::from_millis(1500);
    let cycle_started = Instant::now();

    let Ok((conn, _)) = x11rb::connect(None) else {
        while !stop_flag.load(Ordering::Acquire)
            && !reload_flag.load(Ordering::Acquire)
            && cycle_started.elapsed() < RESCAN_INTERVAL
        {
            thread::sleep(Duration::from_millis(NO_BACKEND_IDLE_SLEEP_MS));
        }
        return;
    };

    let mod_map = conn
        .get_modifier_mapping()
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| {
            crate::paste::ActiveModifierMap::from_x11_reply(
                reply.keycodes_per_modifier(),
                &reply.keycodes,
            )
        });

    let mut prev_keymap = conn
        .query_keymap()
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.keys)
        .unwrap_or([0u8; 32]);

    while !stop_flag.load(Ordering::Acquire)
        && !reload_flag.load(Ordering::Acquire)
        && cycle_started.elapsed() < RESCAN_INTERVAL
    {
        let Ok(cookie) = conn.query_keymap() else {
            break;
        };
        let Ok(reply) = cookie.reply() else {
            break;
        };

        let edges = diff_x11_keymap(&prev_keymap, &reply.keys);
        prev_keymap = reply.keys;

        for (keycode, pressed) in edges {
            if let Some(evdev_code) = keycode.checked_sub(8) {
                let code = KeyCode::new(u16::from(evdev_code));
                if let Some(key) = evdev_keycode_to_trigger_key_with_map(code, mod_map.as_ref()) {
                    dispatch_key_event(shared, key, pressed, started_at, on_trigger);
                }
            }
        }

        thread::sleep(Duration::from_millis(X11_POLL_INTERVAL_MS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evdev_keycode_mapping_handles_modifiers_and_alphanumerics() {
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_LEFTSHIFT),
            Some(TriggerKey::Shift)
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_RIGHTSHIFT),
            Some(TriggerKey::Shift)
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_LEFTCTRL),
            Some(TriggerKey::Control)
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_LEFTALT),
            Some(TriggerKey::Alt)
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_LEFTMETA),
            Some(TriggerKey::Super)
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_V),
            Some(TriggerKey::Key("v".to_string()))
        );
        assert_eq!(
            evdev_keycode_to_trigger_key(KeyCode::KEY_F1),
            Some(TriggerKey::Key("f1".to_string()))
        );
    }

    #[test]
    fn evdev_keycode_mapping_with_swapcaps_modifier_map_swaps_ctrl_and_capslock() {
        let mut table = [0u8; 32];
        table[4] = 0x25; // Lock = physical Left Ctrl (29)
        table[8] = 0x42; // Control = physical CapsLock (58)
        table[9] = 0x69; // Control = physical Right Ctrl (97)
        let map = crate::paste::ActiveModifierMap::from_x11_reply(4, &table);

        // 物理 CapsLock (58) は Control として認識されること
        assert_eq!(
            evdev_keycode_to_trigger_key_with_map(KeyCode::KEY_CAPSLOCK, Some(&map)),
            Some(TriggerKey::Control)
        );
        // 物理 Left Ctrl (29) は capslock として認識されること
        assert_eq!(
            evdev_keycode_to_trigger_key_with_map(KeyCode::KEY_LEFTCTRL, Some(&map)),
            Some(TriggerKey::Key("capslock".to_string()))
        );
        // 物理 Right Ctrl (97) は Control として認識されること
        assert_eq!(
            evdev_keycode_to_trigger_key_with_map(KeyCode::KEY_RIGHTCTRL, Some(&map)),
            Some(TriggerKey::Control)
        );
    }

    #[test]
    fn x11_keycode_mapping_matches_evdev_plus_8_offset() {
        assert_eq!(x11_keycode_to_trigger_key(50), Some(TriggerKey::Shift));
        assert_eq!(x11_keycode_to_trigger_key(37), Some(TriggerKey::Control));
        assert_eq!(
            x11_keycode_to_trigger_key(55),
            Some(TriggerKey::Key("v".to_string()))
        );
        assert_eq!(x11_keycode_to_trigger_key(7), None);
    }

    #[test]
    fn x11_keymap_diff_detects_press_and_release_edges() {
        let mut prev = [0u8; 32];
        let mut curr = [0u8; 32];

        // キーコード 50 (byte 6, bit 2) を押下、キーコード 37 (byte 4, bit 5) を解放
        prev[4] = 1 << 5;
        curr[6] = 1 << 2;

        let edges = diff_x11_keymap(&prev, &curr);
        assert_eq!(edges, vec![(37, false), (50, true)]);
    }

    #[test]
    fn capture_mode_suspends_trigger_and_emits_first_pressed_key() {
        let cfg = TriggerConfig {
            key: "Shift".to_string(),
            tap_count: 2,
            interval_ms: 350,
        };
        let mut state = HookSharedState::new(&cfg);
        let (tx, rx) = mpsc::channel();
        state.capture_tx = Some(tx);

        // 解放イベントは無視し、押下イベントで 1 回だけ送信して録音終了する
        assert!(!state.process_event(TriggerKey::Shift, false, 10));
        assert!(rx.try_recv().is_err());

        assert!(!state.process_event(TriggerKey::Alt, true, 20));
        assert_eq!(rx.try_recv().ok(), Some(TriggerKey::Alt));
        assert!(state.capture_tx.is_none());

        // 録音終了後は通常のダブルタップ検知が動作すること
        assert!(!state.process_event(TriggerKey::Shift, true, 100));
        assert!(!state.process_event(TriggerKey::Shift, false, 140));
        assert!(!state.process_event(TriggerKey::Shift, true, 200));
        assert!(state.process_event(TriggerKey::Shift, false, 240));
    }

    #[test]
    fn virtual_keyboard_guard_skips_clipon_uinput_device() {
        assert!(is_ignored_virtual_device(Some("clipon-virtual-keyboard")));
        assert!(!is_ignored_virtual_device(Some("AT Translated Set 2 keyboard")));
        assert!(!is_ignored_virtual_device(None));
    }

    #[test]
    fn hotplug_detection_triggers_only_when_new_event_path_appears() {
        let seen = vec![
            PathBuf::from("/dev/input/event6"),
            PathBuf::from("/dev/input/event12"),
        ];
        // 同一構成や切断（減少）だけでは不要な再収集を発火しない
        assert!(!has_new_evdev_path(&seen, &seen));
        assert!(!has_new_evdev_path(
            &seen,
            &[PathBuf::from("/dev/input/event12")]
        ));
        // 新規 USB キーボード追加（event25）で確実に検出する
        assert!(has_new_evdev_path(
            &seen,
            &[
                PathBuf::from("/dev/input/event6"),
                PathBuf::from("/dev/input/event12"),
                PathBuf::from("/dev/input/event25"),
            ]
        ));
    }
}
