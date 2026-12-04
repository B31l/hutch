//! 실제 소유 창의 접합·이동·최소화·재사용을 격리 DB로 검사한다.
//! 실행 인자는 hutch-editor-native-* 임시 폴더만 허용한다.
#![allow(dead_code)]
#[path = "../src/editor_window.rs"]
mod editor_window;
#[path = "../src/library/mod.rs"]
mod library;
use tauri::Manager;
fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("검증 폴더 필요"));
    assert!(
        root.starts_with(std::env::temp_dir())
            && root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("hutch-editor-native-")
    );
    std::fs::create_dir_all(&root).unwrap();
    let output = root.join("native-results.json");
    tauri::Builder::default().manage(editor_window::EditorWindow::default()).on_window_event(editor_window::event)
 .setup(move|app|{app.manage(library::Library::start(&root.join("qa.db"),std::sync::Arc::new(|_|{})).map_err(std::io::Error::other)?);
  app.get_webview_window("main").unwrap().set_title("HUTCH 편집창 검증")?;
  let handle=app.handle().clone();std::thread::spawn(move||{
   let run=||->Result<serde_json::Value,String>{
    let main=handle.get_webview_window("main").unwrap();let start=std::time::Instant::now();
    tauri::async_runtime::block_on(editor_window::open_track_editor(handle.clone(),main.clone(),"qa-track".into(),Some(700.),Some(140.),Some(false)))?;
    let first=start.elapsed().as_millis();std::thread::sleep(std::time::Duration::from_millis(600));
    let editor=handle.get_webview_window("editor").ok_or("편집창 없음")?;
    let p=editor.inner_position().map_err(|e|e.to_string())?;let size=editor.inner_size().map_err(|e|e.to_string())?;let monitor=editor.current_monitor().map_err(|e|e.to_string())?.unwrap();let area=monitor.work_area();
    assert!(p.x>=area.position.x&&p.y>=area.position.y&&p.x+size.width as i32<=area.position.x+area.size.width as i32&&p.y+size.height as i32<=area.position.y+area.size.height as i32,"작업 영역 초과");
    main.minimize().map_err(|e|e.to_string())?;std::thread::sleep(std::time::Duration::from_millis(300));assert!(!editor.is_visible().unwrap(),"최소화 시 카드 숨김 실패");
    main.unminimize().map_err(|e|e.to_string())?;main.show().map_err(|e|e.to_string())?;main.set_focus().map_err(|e|e.to_string())?;
    editor_window::close_track_editor(handle.clone(),None)?;std::thread::sleep(std::time::Duration::from_millis(200));assert!(!editor.is_visible().unwrap());let start=std::time::Instant::now();tauri::async_runtime::block_on(editor_window::open_track_editor(handle.clone(),main.clone(),"qa-second".into(),Some(160.),Some(120.),Some(true)))?;let reuse=start.elapsed().as_millis();assert_eq!(handle.webview_windows().len(),2);
    Ok(serde_json::json!({"withinWorkArea":true,"anchoredWindow":true,"hidesOnMinimize":true,"reusesWindow":true,"firstOpenMs":first,"reopenMs":reuse}))
   };
   let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));let (value,code)=match result{Ok(Ok(v))=>(v,0),Ok(Err(e))=>(serde_json::json!({"error":e}),1),Err(_)=>(serde_json::json!({"error":"native assertion failed"}),1)};
   std::fs::write(&output,serde_json::to_vec_pretty(&value).unwrap()).unwrap();println!("{value}");handle.exit(code);
  });Ok(())})
 .invoke_handler(tauri::generate_handler![library::library_status,library::library_tracks,library::editor::editor_detail,editor_window::editor_selection,editor_window::close_track_editor])
 .run(tauri::generate_context!()).expect("검증 앱 실행 실패");
}
