//! Window changes and deferred destruction are serialized off the GUI thread.
//! Never keep the service mutex while waiting on WebView2.
use super::*;
use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::Instant,
};
use tauri::{Monitor, PhysicalSize};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

const GRACE: Duration = Duration::from_secs(6);
#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Mode {
    #[default]
    Main,
    Mini,
    Tray,
}
impl Mode {
    fn label(self) -> Option<&'static str> {
        match self {
            Self::Main => Some("main"),
            Self::Mini => Some("mini"),
            Self::Tray => None,
        }
    }
}
#[derive(Default)]
struct Lifecycle {
    mode: Mode,
    since: Option<Instant>,
    checked: Option<Instant>,
    main_rect: Option<((i32, i32), (i32, i32), bool)>,
}
impl Lifecycle {
    fn ready(&self, label: &str, page: u8, now: Instant) -> bool {
        self.mode.label() != Some(label)
            && !(label == "main" && matches!(page, 2 | 5))
            && self
                .since
                .is_some_and(|t| now.saturating_duration_since(t) >= GRACE)
    }
}
#[derive(Default)]
pub(super) struct Desktop {
    life: Mutex<Lifecycle>,
    page: AtomicU8,
}
pub(super) fn page(app: &AppHandle) -> u8 {
    app.state::<Desktop>().page.load(Ordering::Acquire)
}
#[tauri::command]
pub(super) fn page_changed(window: WebviewWindow, page: u8) -> Reply<()> {
    if window.label() != "main" || page > 5 {
        return Err("页面无效".into());
    }
    window
        .state::<Desktop>()
        .page
        .store(page, Ordering::Release);
    Ok(())
}
pub(super) fn create(app: &AppHandle, label: &str) -> Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .ok_or_else(|| anyhow!("窗口配置缺失"))?;
    let view = tauri::WebviewWindowBuilder::from_config(app, config)?;
    #[cfg(feature = "probe")]
    let view = view.data_directory(directory(app)?.join("WebView"));
    Ok(view.build()?)
}
pub(super) fn remember(app: &AppHandle) -> Result<()> {
    let Some(w) = app.get_webview_window("mini") else {
        return Ok(());
    };
    if w.is_visible()? {
        let p = w.outer_position()?;
        lock(app)?.db.execute(
            "INSERT INTO layout VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET x=?1,y=?2",
            [p.x, p.y],
        )?;
    }
    Ok(())
}
pub fn clamp(
    position: Option<(i32, i32)>,
    bounds: (i32, i32, i32, i32),
    size: (i32, i32),
) -> (i32, i32) {
    let (x, y, w, h) = bounds;
    let (r, b) = (
        (x.saturating_add(w).saturating_sub(size.0)).max(x),
        (y.saturating_add(h).saturating_sub(size.1)).max(y),
    );
    let (px, py) = position.unwrap_or((r.saturating_sub(24), b.saturating_sub(24)));
    (px.clamp(x, r), py.clamp(y, b))
}
fn apply_pin(w: &WebviewWindow, pinned: bool) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    // Keep visibility independent of Tao's cached flags when changing z-order.
    let ok = unsafe {
        SetWindowPos(
            w.hwnd()?.0 as _,
            if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
        )
    };
    ensure!(ok != 0, "无法更改置顶状态");
    Ok(())
}

fn bounds(m: &Monitor) -> (i32, i32, i32, i32) {
    let a = m.work_area();
    (
        a.position.x,
        a.position.y,
        a.size.width as i32,
        a.size.height as i32,
    )
}
fn monitor(w: &WebviewWindow, pos: Option<(i32, i32)>) -> Result<Monitor> {
    pos.and_then(|(x, y)| w.monitor_from_point(x as f64, y as f64).ok().flatten())
        .or_else(|| {
            w.app_handle()
                .get_webview_window("main")
                .and_then(|v| v.current_monitor().ok().flatten())
        })
        .or(w.primary_monitor()?)
        .ok_or_else(|| anyhow!("没有可用的显示器"))
}
// Keep zoom within M2's accepted range. It selects a discrete preset in M3.
fn mini_size(zoom: u16, dpi: f64, area: (i32, i32), source: (i32, i32)) -> (i32, i32) {
    let requested = match zoom {
        150 => 3,
        125..=149 => 2,
        _ => 1,
    };
    let bar = (44. * dpi).ceil() as i32;
    let scale = requested
        .min(area.0 / source.0)
        .min((area.1 - bar) / source.1)
        .max(1);
    (
        (source.0 * scale)
            .max((224. * dpi).ceil() as i32)
            .min(area.0),
        (source.1 * scale + bar)
            .max((238. * dpi).ceil() as i32)
            .min(area.1),
    )
}
pub(super) fn prepare_mini(app: &AppHandle) -> Result<()> {
    let w = window(app, "mini")?;
    let (pref, pos) = {
        let s = lock(app)?;
        let raw =
            s.db.query_row("SELECT x,y FROM layout WHERE id=1", [], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })
            .optional()?;
        (
            s.desk.settings.clone(),
            raw.and_then(|(x, y)| Some((i32::try_from(x).ok()?, i32::try_from(y).ok()?))),
        )
    };
    let m = monitor(&w, pos)?;
    let area = bounds(&m);
    let mut zoom = pref.zoom;
    let mut dims = (240, 192);
    if let Some(s) = scenes(app)?.get(&pref.scene) {
        dims = s.footprint();
        let requested = match zoom {
            150 => 3,
            125..=149 => 2,
            _ => 1,
        };
        zoom = match s.scale(requested) {
            3 => 150,
            2 => 125,
            _ => 100,
        };
    }
    let size = mini_size(zoom, m.scale_factor(), (area.2, area.3), dims);
    let (x, y) = clamp(pos, area, size);
    w.set_focusable(false)?;
    apply_pin(&w, pref.pinned)?;
    w.set_position(PhysicalPosition::new(x, y))?;
    w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32))?;
    Ok(())
}
fn restore_main(w: &WebviewWindow, state: &Lifecycle) -> Result<()> {
    let p = w.outer_position()?;
    // Tauri set_size takes the client area. DWM's invisible resize border
    // belongs to outer_size; feeding it back would grow on every switch.
    let sz = w.inner_size()?;
    let outer = w.outer_size()?;
    let border = (
        outer.width.saturating_sub(sz.width) as i32,
        outer.height.saturating_sub(sz.height) as i32,
    );
    let (pos, size, max) =
        state
            .main_rect
            .unwrap_or(((p.x, p.y), (sz.width as i32, sz.height as i32), false));
    let m = monitor(w, Some(pos))?;
    let area = bounds(&m);
    let available = ((area.2 - border.0).max(1), (area.3 - border.1).max(1));
    let size = (size.0.min(available.0), size.1.min(available.1));
    let (x, y) = clamp(Some(pos), area, (size.0 + border.0, size.1 + border.1));
    let dpi = m.scale_factor();
    w.set_min_size(Some(PhysicalSize::new(
        ((880. * dpi) as u32).min(available.0 as u32),
        ((640. * dpi) as u32).min(available.1 as u32),
    )))?;
    w.set_position(PhysicalPosition::new(x, y))?;
    w.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32))?;
    if max {
        w.maximize()?;
    }
    Ok(())
}
pub(super) fn initial_main(w: &WebviewWindow) -> Result<()> {
    restore_main(w, &Lifecycle::default())
}
fn check_work_area(app: &AppHandle, w: &WebviewWindow) -> Result<()> {
    if w.is_maximized()? {
        return Ok(());
    }
    let p = w.outer_position()?;
    let sz = w.outer_size()?;
    let m = w
        .current_monitor()?
        .or(w.primary_monitor()?)
        .ok_or_else(|| anyhow!("显示器不可用"))?;
    let area = bounds(&m);
    let size = (sz.width as i32, sz.height as i32);
    let outside =
        clamp(Some((p.x, p.y)), area, size) != (p.x, p.y) || size.0 > area.2 || size.1 > area.3;
    if w.label() == "mini" {
        if outside || (w.scale_factor()? - m.scale_factor()).abs() > 0.01 {
            remember(app)?;
            prepare_mini(app)?;
        }
    } else if outside {
        // Allow a user to span displays; recover a lost title bar after unplug.
        let title = w.monitor_from_point(p.x as f64 + 60., p.y as f64 + 20.)?;
        if title.is_none() || w.available_monitors()?.len() == 1 {
            initial_main(w)?;
        }
    }
    Ok(())
}
pub(super) fn visibility(w: &WebviewWindow, visible: bool) -> Result<()> {
    w.emit_to(w.label(), "study-visible", visible)?;
    Ok(())
}
pub(super) fn switch(app: &AppHandle, to: &str) -> Result<()> {
    let target = match to {
        "main" => Mode::Main,
        "mini" => Mode::Mini,
        "tray" => Mode::Tray,
        _ => anyhow::bail!("未知窗口"),
    };
    let desktop = app.state::<Desktop>();
    let mut state = desktop.life.lock().map_err(|_| anyhow!("窗口状态异常"))?;
    remember(app)?;
    // Build the target first. A failed creation leaves the source available.
    if let Some(label) = target.label() {
        let view = match app.get_webview_window(label) {
            Some(v) => v,
            None => create(app, label)?,
        };
        if target == Mode::Mini {
            prepare_mini(app)?;
            unsafe {
                ShowWindow(view.hwnd()?.0 as _, SW_SHOWNOACTIVATE);
            }
        } else {
            if !view.is_visible()? && !view.is_minimized()? && !view.is_maximized()? {
                restore_main(&view, &state)?;
            }
            view.show()?;
            view.unminimize()?;
            view.set_focus()?;
        }
    }
    for label in ["main", "mini"] {
        if Some(label) == target.label() {
            continue;
        }
        if let Some(w) = app.get_webview_window(label) {
            if w.is_visible()? {
                if label == "main" {
                    if !w.is_minimized()? {
                        let p = w.outer_position()?;
                        let s = w.inner_size()?;
                        state.main_rect = Some((
                            (p.x, p.y),
                            (s.width as i32, s.height as i32),
                            w.is_maximized()?,
                        ));
                    }
                    w.hide()?;
                } else {
                    unsafe {
                        ShowWindow(w.hwnd()?.0 as _, SW_HIDE);
                    }
                }
            }
            let _ = visibility(&w, false);
        }
    }
    state.mode = target;
    state.since = Some(Instant::now());
    state.checked = state.since;
    drop(state);
    if let Some(label) = target.label() {
        visibility(&window(app, label)?, true)?;
        sync(app)?;
    }
    Ok(())
}
pub(super) fn request(app: &AppHandle, action: &str) {
    let app = app.clone();
    let action = action.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let result = if action == "quit" {
            quit(&app)
        } else {
            switch(&app, &action)
        };
        if let Err(e) = result {
            let _ = app.emit("study-error", e.to_string());
        }
    });
}
// Called once per heartbeat. Only a visible view receives second ticks.
pub(super) fn maintain(app: &AppHandle) -> Result<Option<&'static str>> {
    let d = app.state::<Desktop>();
    let Ok(mut s) = d.life.try_lock() else {
        return Ok(None);
    };
    for label in ["main", "mini"] {
        if s.ready(label, page(app), Instant::now()) {
            if let Some(w) = app.get_webview_window(label) {
                if !w.is_visible()? {
                    w.destroy()?;
                }
            }
        }
    }
    if let Some(label) = s.mode.label() {
        if let Some(w) = app.get_webview_window(label) {
            if w.is_visible()? && !w.is_minimized()? {
                if s.checked
                    .is_none_or(|i| i.elapsed() >= Duration::from_secs(5))
                {
                    s.checked = Some(Instant::now());
                    check_work_area(app, &w)?;
                }
                return Ok(Some(label));
            }
        }
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_stale_release_and_protect_edits() {
        let start = Instant::now();
        let mut s = Lifecycle {
            mode: Mode::Mini,
            since: Some(start),
            ..Default::default()
        };
        assert!(!s.ready("main", 0, start));
        assert!(s.ready("main", 0, start + GRACE));
        assert!(!s.ready("main", 2, start + GRACE));
        s.mode = Mode::Main;
        assert!(!s.ready("main", 0, start + GRACE));
        s.mode = Mode::Tray;
        assert!(s.ready("mini", 0, start + GRACE));
    }
    #[test]
    fn dpi_bounds_and_legacy_zoom() {
        assert_eq!(mini_size(80, 1., (1920, 1040), (240, 192)), (240, 238));
        assert_eq!(mini_size(125, 1.5, (1920, 1040), (240, 192)), (480, 450));
        assert_eq!(mini_size(150, 2., (560, 520), (240, 192)), (480, 476));
        assert_eq!(
            clamp(
                Some((i32::MIN, i32::MAX)),
                (-1080, -400, 1080, 1880),
                (480, 476)
            ),
            (-1080, 1004)
        );
    }
}
