//! 하나의 메인 창에서 관리 화면을 접고 펼친다. 재생바·Audio·WebView는 교체하지 않는다.
#[path = "player_window_shape.rs"]
mod shape;
use std::sync::Mutex;
use tauri::{Emitter, Manager, PhysicalPosition, WebviewWindow};
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub gap: u32,
    #[serde(default)]
    gap_revision: u8,
    x: Option<i32>,
    y: Option<i32>,
    anchor: Option<usize>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            gap: 24,
            gap_revision: 1,
            x: None,
            y: None,
            anchor: None,
        }
    }
}
#[derive(Default)]
pub struct PlayerWindow {
    preferences: Mutex<Preferences>,
    compact: Mutex<bool>,
    layout: Mutex<(u32, bool)>,
    drag: Mutex<Option<(i32, i32, f64)>>,
    restore: Mutex<(u64, bool)>,
    last_bar: Mutex<Option<(i32, i32, u32, u32)>>,
}
#[derive(Clone, Copy, Debug)]
struct Area {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}
#[derive(Clone, serde::Serialize)]
pub struct Layout {
    compact: bool,
    above: bool,
    top: f64,
}
#[derive(serde::Serialize)]
pub struct Panel {
    above: bool,
    height: f64,
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn targets(a: Area, w: u32, h: u32, gap: u32) -> [(i32, i32); 6] {
    let gx = gap.min(a.w.saturating_sub(w) / 2) as i32;
    let gy = gap.min(a.h.saturating_sub(h) / 2) as i32;
    let xs = [
        a.x + gx,
        a.x + (a.w.saturating_sub(w) / 2) as i32,
        a.x + a.w.saturating_sub(w) as i32 - gx,
    ];
    let ys = [a.y + gy, a.y + a.h.saturating_sub(h) as i32 - gy];
    [
        (xs[0], ys[0]),
        (xs[1], ys[0]),
        (xs[2], ys[0]),
        (xs[0], ys[1]),
        (xs[1], ys[1]),
        (xs[2], ys[1]),
    ]
}
fn placement(
    a: Area,
    w: u32,
    h: u32,
    x: i32,
    y: i32,
    gap: u32,
    threshold: u32,
) -> (i32, i32, Option<usize>) {
    let points = targets(a, w, h, gap);
    if let Some((i, d)) = points
        .iter()
        .enumerate()
        .map(|(i, (px, py))| (i, px.abs_diff(x).max(py.abs_diff(y))))
        .min_by_key(|v| v.1)
    {
        if d <= threshold {
            return (points[i].0, points[i].1, Some(i));
        }
    }
    (
        x.clamp(a.x, a.x + a.w.saturating_sub(w) as i32),
        y.clamp(a.y, a.y + a.h.saturating_sub(h) as i32),
        None,
    )
}
fn metrics(w: &WebviewWindow, x: i32, y: i32) -> Result<(Area, f64), String> {
    let m = w
        .monitor_from_point(x as f64, y as f64)
        .map_err(error)?
        .or(w.current_monitor().map_err(error)?)
        .ok_or("모니터를 찾을 수 없습니다.")?;
    let a = m.work_area();
    Ok((
        Area {
            x: a.position.x,
            y: a.position.y,
            w: a.size.width,
            h: a.size.height,
        },
        m.scale_factor(),
    ))
}
fn main(app: &tauri::AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or("메인 창을 찾을 수 없습니다.".into())
}
fn full_offset(height: u32, scale: f64) -> u32 {
    height.saturating_sub((88. * scale).round() as u32)
}
fn base(w: &WebviewWindow) -> Result<(i32, i32, u32, u32), String> {
    let p = w.inner_position().map_err(error)?;
    let s = w.inner_size().map_err(error)?;
    let state = w.state::<PlayerWindow>();
    let top = if *state.compact.lock().map_err(error)? {
        state.layout.lock().map_err(error)?.0
    } else {
        full_offset(s.height, w.scale_factor().map_err(error)?)
    };
    let mut cached = state.last_bar.lock().map_err(error)?;
    if p.x <= -30000 || p.y <= -30000 || s.width == 0 || s.height == 0 {
        return cached.ok_or("이전 재생바 위치를 찾을 수 없습니다.".into());
    }
    let result = (
        p.x,
        p.y + top as i32,
        s.width,
        (64. * w.scale_factor().map_err(error)?).round() as u32,
    );
    *cached = Some(result);
    Ok(result)
}
fn save(app: &tauri::AppHandle, p: &Preferences) -> Result<(), String> {
    let file = app
        .path()
        .app_data_dir()
        .map_err(error)?
        .join("player-window.json");
    std::fs::write(file, serde_json::to_vec(p).map_err(error)?).map_err(error)
}
pub fn initialize(app: &tauri::AppHandle) {
    if let Some(mut p) = app
        .path()
        .app_data_dir()
        .ok()
        .and_then(|p| std::fs::read(p.join("player-window.json")).ok())
        .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
    {
        if p.gap_revision == 0 {
            if p.gap == 32 { p.gap = 24; }
            p.gap_revision = 1;
        }
        p.gap = p.gap.clamp(24, 96);
        let _ = save(app, &p);
        *app.state::<PlayerWindow>().preferences.lock().unwrap() = p;
    }
    if let Ok(w) = main(app) {
        let _ = base(&w);
        let _ = shape::reset(&w);
    }
}
fn move_client(w: &WebviewWindow, x: i32, y: i32) -> Result<(), String> {
    let inside = w.inner_position().map_err(error)?;
    let outside = w.outer_position().map_err(error)?;
    if inside.x != x || inside.y != y {
        w.set_position(PhysicalPosition::new(
            x - (inside.x - outside.x),
            y - (inside.y - outside.y),
        ))
        .map_err(error)?;
    }
    Ok(())
}
fn compact_layout(w: &WebviewWindow, x: i32, y: i32) -> Result<Layout, String> {
    let size = w.inner_size().map_err(error)?;
    let scale = w.scale_factor().map_err(error)?;
    let bar = (64. * scale).round() as u32;
    let (a, _) = metrics(w, x + (size.width / 2) as i32, y + (bar / 2) as i32)?;
    let up = (y - a.y).max(0);
    let down = (a.y + a.h as i32 - y - bar as i32).max(0);
    let above = up >= down;
    let top = if above {
        full_offset(size.height, scale)
    } else {
        0
    };
    move_client(w, x, y - top as i32)?;
    *w.state::<PlayerWindow>().layout.lock().map_err(error)? = (top, above);
    shape::apply(w, size.width, top, bar, None)?;
    let layout = Layout {
        compact: true,
        above,
        top: top as f64 / scale,
    };
    w.emit("hutch-compact-layout", layout.clone())
        .map_err(error)?;
    Ok(layout)
}
#[tauri::command]
pub async fn player_window_show(app: tauri::AppHandle) -> Result<(), String> {
    let w = main(&app)?;
    let state = app.state::<PlayerWindow>();
    {
        let mut r = state.restore.lock().map_err(error)?;
        r.0 = r.0.wrapping_add(1);
        r.1 = false;
    }
    let (x, y, _, _) = base(&w)?;
    *state.compact.lock().map_err(error)? = true;
    if w.is_minimized().unwrap_or(false) {
        w.unminimize().map_err(error)?;
    }
    compact_layout(&w, x, y)?;
    w.set_always_on_top(true).map_err(error)?;
    if w.is_minimized().unwrap_or(false) {
        w.unminimize().map_err(error)?;
    }
    Ok(())
}
fn restore_position(a: Area, w: u32, h: u32, x: i32, y: i32, offset: u32) -> (i32, i32) {
    (
        x.clamp(a.x, a.x + a.w.saturating_sub(w) as i32),
        (y - offset as i32).clamp(a.y, a.y + a.h.saturating_sub(h) as i32),
    )
}
#[tauri::command]
pub fn player_window_restore(app: tauri::AppHandle) -> Result<(), String> {
    let w = main(&app)?;
    let state = app.state::<PlayerWindow>();
    if !*state.compact.lock().map_err(error)? {
        if w.is_minimized().unwrap_or(false) {
            w.unminimize().map_err(error)?;
        }
        w.show().map_err(error)?;
        w.set_focus().map_err(error)?;
        return Ok(());
    }
    let (x, y, width, bar) = base(&w)?;
    let (a, scale) = metrics(&w, x + (width / 2) as i32, y + (bar / 2) as i32)?;
    let size = w.inner_size().map_err(error)?;
    let offset = full_offset(size.height, scale);
    let (mx, my) = restore_position(a, size.width, size.height, x, y, offset);
    move_client(&w, mx, my)?;
    *state.layout.lock().map_err(error)? = (offset, true);
    shape::apply(&w, size.width, offset, bar, None)?;
    let token = {
        let mut r = state.restore.lock().map_err(error)?;
        r.0 = r.0.wrapping_add(1);
        r.1 = true;
        r.0
    };
    w.emit(
        "hutch-compact-layout",
        Layout {
            compact: false,
            above: true,
            top: offset as f64 / scale,
        },
    )
    .map_err(error)?;
    w.emit("hutch-main-restore", token).map_err(error)?;
    let fallback = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let _ = finish_restore(&fallback, token);
    });
    Ok(())
}
fn finish_restore(app: &tauri::AppHandle, token: u64) -> Result<(), String> {
    let state = app.state::<PlayerWindow>();
    {
        let mut r = state.restore.lock().map_err(error)?;
        if !r.1 || r.0 != token {
            return Ok(());
        }
        r.1 = false;
    }
    let w = main(app)?;
    let size = w.inner_size().map_err(error)?;
    let scale = w.scale_factor().map_err(error)?;
    let top = full_offset(size.height, scale);
    let bottom = top + (64. * scale).round() as u32;
    let reduced = std::env::var_os("HUTCH_NO_WINDOW_ANIMATION").is_some();
    let frames = if reduced { 1 } else { 10 };
    for i in 1..=frames {
        {
            let r = state.restore.lock().map_err(error)?;
            if r.0 != token || r.1 {
                return Ok(());
            }
        }
        if !*state.compact.lock().map_err(error)? {
            return Ok(());
        }
        let t = i as f64 / frames as f64;
        let eased = 1. - (1. - t).powi(3);
        let y = (top as f64 * (1. - eased)).round() as u32;
        let end = bottom + ((size.height - bottom) as f64 * eased).round() as u32;
        shape::apply(&w, size.width, y, end - y, None)?;
        if frames > 1 {
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
    }
    *state.compact.lock().map_err(error)? = false;
    shape::reset(&w)?;
    w.set_always_on_top(false).map_err(error)?;
    w.set_focus().map_err(error)?;
    Ok(())
}
#[tauri::command]
pub fn player_window_finish_restore(
    window: WebviewWindow,
    app: tauri::AppHandle,
    token: u64,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("메인 창에서만 사용할 수 있습니다.".into());
    }
    std::thread::spawn(move || {
        let _ = finish_restore(&app, token);
    });
    Ok(())
}
#[tauri::command]
pub fn player_window_panel(
    window: WebviewWindow,
    height: u32,
    left: Option<f64>,
    width: Option<f64>,
) -> Result<Panel, String> {
    let state = window.state::<PlayerWindow>();
    if window.label() != "main" || !*state.compact.lock().map_err(error)? {
        return Ok(Panel {
            above: true,
            height: 360.,
        });
    }
    let (top, above) = *state.layout.lock().map_err(error)?;
    let size = window.inner_size().map_err(error)?;
    let scale = window.scale_factor().map_err(error)?;
    let bar = (64. * scale).round() as u32;
    let available = if above {
        top
    } else {
        size.height.saturating_sub(top + bar)
    };
    let h = ((height.min(360) as f64 * scale).round() as u32).min(available);
    let popup = if h == 0 {
        None
    } else {
        let w = (width.filter(|v| v.is_finite() && *v > 0.).unwrap_or(340.) * scale)
            .round()
            .min(size.width as f64) as i32;
        let x = left
            .filter(|v| v.is_finite())
            .map(|v| (v * scale).round() as i32)
            .unwrap_or(size.width as i32 - w)
            .clamp(0, size.width as i32 - w);
        Some((
            x,
            if above {
                top as i32 - h as i32
            } else {
                (top + bar) as i32
            },
            w,
            h as i32,
        ))
    };
    shape::apply(&window, size.width, top, bar, popup)?;
    Ok(Panel {
        above,
        height: available as f64 / scale,
    })
}
#[tauri::command]
pub fn player_window_drag(
    window: WebviewWindow,
    dx: f64,
    dy: f64,
    finish: bool,
) -> Result<(), String> {
    let state = window.state::<PlayerWindow>();
    if window.label() != "main" || !*state.compact.lock().map_err(error)? {
        return Ok(());
    }
    if !dx.is_finite() || !dy.is_finite() || dx.abs() > 100000. || dy.abs() > 100000. {
        return Err("이동 좌표가 올바르지 않습니다.".into());
    }
    let mut drag = state.drag.lock().map_err(error)?;
    let (x, y, scale) = if let Some(v) = *drag {
        v
    } else {
        let (x, y, _, _) = base(&window)?;
        let v = (x, y, window.scale_factor().map_err(error)?);
        *drag = Some(v);
        v
    };
    let top = state.layout.lock().map_err(error)?.0;
    let nx = x + (dx * scale).round() as i32;
    let ny = y + (dy * scale).round() as i32;
    move_client(&window, nx, ny - top as i32)?;
    if finish {
        *drag = None;
        drop(drag);
        let (_, _, w, h) = base(&window)?;
        let (a, s) = metrics(&window, nx + (w / 2) as i32, ny + (h / 2) as i32)?;
        let mut p = state.preferences.lock().map_err(error)?;
        let (px, py, anchor) = placement(
            a,
            w,
            h,
            nx,
            ny,
            (p.gap as f64 * s).round() as u32,
            (32. * s).round() as u32,
        );
        compact_layout(&window, px, py)?;
        p.x = Some(px);
        p.y = Some(py);
        p.anchor = anchor;
        save(window.app_handle(), &p)?;
    }
    Ok(())
}
#[tauri::command]
pub fn player_window_settings(
    app: tauri::AppHandle,
    gap: Option<u32>,
) -> Result<Preferences, String> {
    let state = app.state::<PlayerWindow>();
    let mut p = state.preferences.lock().map_err(error)?;
    if let Some(g) = gap {
        p.gap = g.clamp(24, 96);
        save(&app, &p)?;
        if *state.compact.lock().map_err(error)? {
            let w = main(&app)?;
            let (x, y, width, height) = base(&w)?;
            let (a, scale) = metrics(&w, x + (width / 2) as i32, y + (height / 2) as i32)?;
            if let Some(i) = p.anchor.filter(|i| *i < 6) {
                let (nx, ny) = targets(a, width, height, (p.gap as f64 * scale).round() as u32)[i];
                compact_layout(&w, nx, ny)?;
            }
        }
    }
    Ok(p.clone())
}
pub fn event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() == "main" {
        if !window.is_minimized().unwrap_or(true)
            && matches!(
                event,
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
            )
        {
            if let Ok(w) = main(window.app_handle()) {
                let _ = base(&w);
            }
        }
        if let tauri::WindowEvent::Resized(_) = event {
            if window.is_minimized().unwrap_or(false) {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = player_window_show(app).await;
                });
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six_points_respect_work_area_and_gap() {
        let a = Area {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        assert_eq!(
            targets(a, 808, 64, 12),
            [
                (12, 12),
                (556, 12),
                (1100, 12),
                (12, 964),
                (556, 964),
                (1100, 964)
            ]
        );
    }
    #[test]
    fn free_move_snaps_only_near_both_axes() {
        let a = Area {
            x: 0,
            y: 0,
            w: 1920,
            h: 1040,
        };
        assert_eq!(placement(a, 808, 64, 570, 950, 12, 32), (556, 964, Some(4)));
        assert_eq!(placement(a, 808, 64, 700, 500, 12, 32), (700, 500, None));
    }
    #[test]
    fn restore_keeps_bar_position_when_room_exists() {
        let a = Area {
            x: 0,
            y: 0,
            w: 2560,
            h: 1392,
        };
        assert_eq!(restore_position(a, 808, 808, 826, 1000, 720), (826, 280));
        assert_eq!(restore_position(a, 808, 808, 12, 12, 720), (12, 0));
    }
    #[test]
    fn bottom_gap_reserves_status_row_when_unfolding() {
        for scale in [1., 1.5, 2.] {
            for gap in [24., 32.] {
                let a = Area {
                    x: 0,
                    y: 0,
                    w: (1920. * scale) as u32,
                    h: (1040. * scale) as u32,
                };
                let width = (808. * scale) as u32;
                let height = (808. * scale) as u32;
                let bar = (64. * scale) as u32;
                let (x, y) = targets(a, width, bar, (gap * scale) as u32)[4];
                let (mx, my) = restore_position(a, width, height, x, y, full_offset(height, scale));
                assert_eq!(mx, x);
                assert_eq!(my + full_offset(height, scale) as i32, y);
                assert!(my + height as i32 <= a.y + a.h as i32);
            }
        }
    }
}
