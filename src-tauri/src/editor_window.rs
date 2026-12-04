//! 클릭한 행의 화면 좌표에 재사용 가능한 소유 편집 카드를 연다.
//! HTML 영역 밖으로 표시하되 모니터 작업 영역 안으로 위치를 보정한다.
use std::sync::Mutex;
use tauri::{
    Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
#[derive(Clone, serde::Serialize)]
pub struct Selection {
    id: String,
    keyboard: bool,
}
#[derive(Default)]
pub struct EditorWindow {
    selection: Mutex<Option<Selection>>,
}
#[tauri::command]
pub fn editor_selection(state: tauri::State<'_, EditorWindow>) -> Option<Selection> {
    state.selection.lock().ok()?.clone()
}
fn placement(x: i32, y: i32, width: u32, height: u32, area: (i32, i32, u32, u32)) -> (i32, i32) {
    let (left, top, w, h) = area;
    let right = left.saturating_add(w as i32);
    let bottom = top.saturating_add(h as i32);
    let x = if x.saturating_add(width as i32) > right {
        x - width as i32
    } else {
        x
    };
    let y = if y.saturating_add(height as i32) > bottom {
        y - height as i32
    } else {
        y
    };
    (
        x.clamp(left, (right - width as i32).max(left)),
        y.clamp(top, (bottom - height as i32).max(top)),
    )
}
#[tauri::command]
pub async fn open_track_editor(
    app: tauri::AppHandle,
    window: WebviewWindow,
    id: String,
    x: Option<f64>,
    y: Option<f64>,
    keyboard: Option<bool>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("메인 창에서 열어 주세요.".into());
    }
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let origin = window.inner_position().map_err(|e| e.to_string())?;
    let (x, y) = match (x, y) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => (
            origin.x + (x * scale).round() as i32,
            origin.y + (y * scale).round() as i32,
        ),
        _ => {
            let p = window.cursor_position().map_err(|e| e.to_string())?;
            (p.x as i32, p.y as i32)
        }
    };
    let monitor = window
        .monitor_from_point(x as f64, y as f64)
        .map_err(|e| e.to_string())?
        .or(window.current_monitor().map_err(|e| e.to_string())?)
        .ok_or("모니터를 찾을 수 없습니다.")?;
    let factor = monitor.scale_factor();
    let area = monitor.work_area();
    let width = ((400. * factor).round() as u32).min(area.size.width);
    let height = ((500. * factor).round() as u32).min(area.size.height);
    let editor = match app.get_webview_window("editor") {
        Some(w) => w,
        None => {
            let builder = WebviewWindowBuilder::new(
                &app,
                "editor",
                WebviewUrl::App("index.html?editor=1".into()),
            )
            .title("HUTCH · 메타데이터")
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            .inner_size(400., 500.);
            #[cfg(windows)]
            let builder = builder.owner(&window).map_err(|e| e.to_string())?;
            builder.build().map_err(|e| e.to_string())?
        }
    };
    *app.state::<EditorWindow>()
        .selection
        .lock()
        .map_err(|e| e.to_string())? = Some(Selection {
        id: id.clone(),
        keyboard: keyboard.unwrap_or(false),
    });
    let (x, y) = placement(
        x,
        y,
        width,
        height,
        (
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
        ),
    );
    editor
        .set_size(PhysicalSize::new(width, height))
        .map_err(|e| e.to_string())?;
    let p = editor.inner_position().map_err(|e| e.to_string())?;
    let o = editor.outer_position().map_err(|e| e.to_string())?;
    editor
        .set_position(PhysicalPosition::new(x + o.x - p.x, y + o.y - p.y))
        .map_err(|e| e.to_string())?;
    app.emit_to(
        "editor",
        "track-editor-selection",
        Selection {
            id,
            keyboard: keyboard.unwrap_or(false),
        },
    )
    .map_err(|e| e.to_string())?;
    editor.show().map_err(|e| e.to_string())?;
    editor.set_focus().map_err(|e| e.to_string())
}
#[tauri::command]
pub fn close_track_editor(app: tauri::AppHandle, return_focus: Option<bool>) -> Result<(), String> {
    *app.state::<EditorWindow>()
        .selection
        .lock()
        .map_err(|e| e.to_string())? = None;
    if let Some(w) = app.get_webview_window("editor") {
        w.hide().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn ShowWindow(hwnd: *mut std::ffi::c_void, command: i32) -> i32;
            }
            unsafe {
                ShowWindow(w.hwnd().map_err(|e| e.to_string())?.0, 0);
            }
        }
    }
    if return_focus.unwrap_or(false) {
        if let Some(main) = app.get_webview_window("main") {
            main.set_focus().map_err(|e| e.to_string())?;
        }
    }
    app.emit_to("main", "track-editor-closed", return_focus.unwrap_or(false))
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn editor_drag(app: tauri::AppHandle) -> Result<(), String> {
    app.get_webview_window("editor")
        .ok_or("편집창 없음")?
        .start_dragging()
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn editor_focus(app: tauri::AppHandle) -> Result<(), String> {
    app.get_webview_window("editor")
        .ok_or("편집창 없음")?
        .set_focus()
        .map_err(|e| e.to_string())
}
pub fn event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window
        .app_handle()
        .state::<EditorWindow>()
        .selection
        .lock()
        .map(|s| s.is_none())
        .unwrap_or(true)
    {
        return;
    }
    let dismiss = match (window.label(), event) {
        ("editor", tauri::WindowEvent::Focused(false)) => true,
        ("main", tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Focused(true)) => true,
        _ => false,
    };
    if dismiss {
        let _ = window.app_handle().emit_to("editor", "editor-dismiss", ());
    }
    if window.label() == "editor" {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = window
                .app_handle()
                .emit_to("editor", "editor-close-request", ());
        }
    }
    if window.label() == "main"
        && matches!(event, tauri::WindowEvent::Resized(_))
        && window.is_minimized().unwrap_or(false)
    {
        if let Some(editor) = window.app_handle().get_webview_window("editor") {
            let _ = editor.hide();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_and_negative_monitors() {
        assert_eq!(
            placement(100, 120, 400, 560, (0, 0, 1920, 1040)),
            (100, 120)
        );
        assert_eq!(
            placement(1900, 1000, 400, 560, (0, 0, 1920, 1040)),
            (1500, 440)
        );
        assert_eq!(
            placement(-20, 900, 400, 560, (-1920, 0, 1920, 1040)),
            (-420, 340)
        );
        assert_eq!(placement(10, 10, 400, 560, (0, 0, 320, 400)), (0, 0));
    }
}
