//! 브라우저 탐색·인쇄·확대 단축키를 네이티브 WebView에서도 막는다. F12와 편집 단축키는 유지한다.
pub fn blocked(key: u32, ctrl: bool, alt: bool, shift: bool) -> bool {
    if ctrl && shift && matches!(key, 0x52 | 0x50) {
        return false;
    }
    matches!(key, 0x70 | 0x72 | 0x74 | 0x75 | 0x76 | 0x7a)
        || (alt && matches!(key, 0x25 | 0x27))
        || (ctrl
            && matches!(
                key,
                0x47 | 0x50
                    | 0x53
                    | 0x52
                    | 0x55
                    | 0x4c
                    | 0x4f
                    | 0x4e
                    | 0x54
                    | 0x57
                    | 0x30
                    | 0xbb
                    | 0xbd
                    | 0x6b
                    | 0x6d
            ))
        || (ctrl && shift && matches!(key, 0x49 | 0x4a | 0x43))
}
#[cfg(windows)]
pub fn configure(webview: &tauri::Webview) {
    let label = webview.label().to_string();
    let _ = webview.with_webview(move |platform| unsafe {
        static TOKENS: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, i64>>,
        > = std::sync::OnceLock::new();
        use webview2_com::AcceleratorKeyPressedEventHandler;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetKeyState(key: i32) -> i16;
        }
        let controller = platform.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(settings) = core.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(false);
                let _ = settings.SetIsZoomControlEnabled(false);
            }
        }
        let callback = AcceleratorKeyPressedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                let mut key = 0;
                args.VirtualKey(&mut key)?;
                if blocked(
                    key,
                    GetKeyState(0x11) < 0,
                    GetKeyState(0x12) < 0,
                    GetKeyState(0x10) < 0,
                ) {
                    args.SetHandled(true)?;
                }
            }
            Ok(())
        }));
        let mut tokens = TOKENS
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(previous) = tokens.remove(&label) {
            let _ = controller.remove_AcceleratorKeyPressed(previous);
        }
        let mut token = 0;
        if controller
            .add_AcceleratorKeyPressed(&callback, &mut token)
            .is_ok()
        {
            tokens.insert(label, token);
        }
    });
}
#[cfg(not(windows))]
pub fn configure(_: &tauri::Webview) {}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_editing_and_f12() {
        for key in [0x72, 0x74] {
            assert!(blocked(key, false, false, false));
        }
        assert!(blocked(0x50, true, false, false));
        for key in [0x43, 0x56, 0x58, 0x5a, 0x46] {
            assert!(!blocked(key, true, false, false));
        }
        assert!(!blocked(0x7b, false, false, false));
        assert!(!blocked(0x52, true, false, true));
        assert!(!blocked(0x50, true, false, true));
    }
}

/// 검색창에서 브라우저로 여는 주소는 실제 YouTube HTTPS 호스트만 허용한다.
pub(crate) fn youtube_url(text:&str)->Result<tauri::Url,String>{let url=tauri::Url::parse(text).map_err(|_|"주소를 확인해 주세요.")?;if url.scheme()!="https"||!url.username().is_empty()||url.password().is_some()||url.port().is_some()||!matches!(url.host_str(),Some("youtube.com"|"www.youtube.com"|"music.youtube.com"|"m.youtube.com"|"youtu.be")){return Err("YouTube HTTPS 주소만 지원합니다.".into())}Ok(url)}
#[tauri::command]pub fn open_youtube(app:tauri::AppHandle,url:String)->Result<(),String>{use tauri_plugin_opener::OpenerExt;app.opener().open_url(youtube_url(&url)?.as_str(),None::<&str>).map_err(|e|e.to_string())}
#[cfg(test)]mod youtube_tests{use super::*;#[test]fn only_youtube_https_urls_open(){for url in ["https://youtu.be/abcdefghijk","https://www.youtube.com/results?search_query=test"]{assert!(youtube_url(url).is_ok());}for url in ["javascript:alert(1)","http://youtube.com/watch?v=x","https://youtube.com.evil.test/watch?v=x","https://user@youtube.com/watch?v=x","https://youtube.com:8080/watch?v=x","file:///C:/test"]{assert!(youtube_url(url).is_err(),"{url}");}}}
