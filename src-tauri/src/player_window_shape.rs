//! ULLIM과 같은 고정 캔버스 방식. 실제 창은 유지하고 바·열린 패널 부분만 표시/입력받는다.
use tauri::WebviewWindow;
pub fn apply(
    window: &WebviewWindow,
    width: u32,
    bar_top: u32,
    bar_height: u32,
    popup: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        type Handle = *mut std::ffi::c_void;
        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Handle;
            fn CombineRgn(dest: Handle, a: Handle, b: Handle, mode: i32) -> i32;
            fn EqualRgn(a: Handle, b: Handle) -> i32;
            fn DeleteObject(object: Handle) -> i32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowRgn(hwnd: Handle, region: Handle, redraw: i32) -> i32;
            fn GetWindowRgn(hwnd: Handle, region: Handle) -> i32;
        }
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as Handle;
        let inside = window.inner_position().map_err(|e| e.to_string())?;
        let outside = window.outer_position().map_err(|e| e.to_string())?;
        let ox = inside.x - outside.x;
        let oy = inside.y - outside.y;
        let region = CreateRectRgn(
            ox,
            oy + bar_top as i32,
            ox + width as i32,
            oy + (bar_top + bar_height) as i32,
        );
        if region.is_null() {
            return Err("재생바 영역을 만들지 못했습니다.".into());
        }
        if let Some((x, y, w, h)) = popup {
            let panel = CreateRectRgn(ox + x, oy + y, ox + x + w, oy + y + h);
            if panel.is_null() {
                DeleteObject(region);
                return Err("패널 영역을 만들지 못했습니다.".into());
            }
            let result = CombineRgn(region, region, panel, 2);
            DeleteObject(panel);
            if result == 0 {
                DeleteObject(region);
                return Err("패널 영역을 합치지 못했습니다.".into());
            }
        }
        let previous = CreateRectRgn(0, 0, 0, 0);
        let unchanged = !previous.is_null()
            && GetWindowRgn(hwnd, previous) != 0
            && EqualRgn(previous, region) != 0;
        if !previous.is_null() {
            DeleteObject(previous);
        }
        if unchanged {
            DeleteObject(region);
            return Ok(());
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
            return Err("재생바 표시 영역을 적용하지 못했습니다.".into());
        }
        // 성공한 region 소유권은 Windows로 이전된다.
    }
    #[cfg(not(windows))]
    {
        let _ = (window, width, bar_top, bar_height, popup);
    }
    Ok(())
}

/// 전체 보기에서도 client 영역만 남긴다. 마스크를 없애면 Windows의 숨은 두꺼운 프레임이 노출된다.
pub fn reset(window: &tauri::WebviewWindow) -> Result<(), String> {
    let size = window.inner_size().map_err(|e| e.to_string())?;
    apply(window, size.width, 0, size.height, None)
}
