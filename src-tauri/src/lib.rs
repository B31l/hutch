//! 창·폴더 감시·로컬 재생을 초기화하고 Vue에 필요한 명령만 노출한다.
mod browser;
mod updates;
mod profile_safety;
mod player_window;
mod editor_window;
mod library;
use tauri::{Emitter, Manager};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _=player_window::player_window_restore(app.clone());
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(player_window::PlayerWindow::default())
        .manage(editor_window::EditorWindow::default())
        .on_window_event(|window,event|{editor_window::event(window,event);player_window::event(window,event);})
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                browser::configure(webview);
            }
        })
        .setup(|app| {
            if cfg!(debug_assertions)&&app.config().identifier!="com.hutch.app.dev"{
                return Err(std::io::Error::other("개발 앱은 yarn desktop으로 실행하세요. 실사용 데이터로 개발 실행하지 않습니다.").into());
            }
            // 작은 화면·배율에서도 고정 창이 작업 영역을 넘지 않게 최초 크기만 보정한다.
            if let Some(window) = app.get_webview_window("main") {
                if let Some(monitor) = window.current_monitor()? {
                    let area = monitor.work_area();
                    let size = window.inner_size()?;
                    window.set_size(tauri::PhysicalSize::new(
                        size.width.min(area.size.width),
                        size.height.min(area.size.height),
                    ))?;
                    window.center()?;
                }
            }
            let root = app.path().app_data_dir()?;
            std::fs::create_dir_all(&root)?;
            let version=app.config().version.as_deref().unwrap_or(env!("CARGO_PKG_VERSION")).to_string();
            profile_safety::prepare(&root,&version).map_err(std::io::Error::other)?;
            player_window::initialize(app.handle());
            let handle = app.handle().clone();
            let service = library::Library::start(
                &root.join("hutch.db"),
                std::sync::Arc::new(move |status| {
                    let _ = handle.emit("hutch-library-changed", status);
                }),
            )
            .map_err(std::io::Error::other)?;
            if let Some(folder) = service.status().map_err(std::io::Error::other)?.root {
                let _ = app.asset_protocol_scope().allow_directory(folder, true);
            }
            app.manage(service);
            library::downloads::start(app.handle(),root.join(".hutch-downloads")).map_err(std::io::Error::other)?;
            profile_safety::commit(&root,&version).map_err(std::io::Error::other)?;
            updates::initialize(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            updates::update_status,updates::update_check,updates::update_install,
            player_window::player_window_show,player_window::player_window_restore,
            player_window::player_window_finish_restore,player_window::player_window_drag,player_window::player_window_panel,player_window::player_window_settings,
            library::downloads::tools::download_update_tool,
            library::downloads::download_list,
            library::downloads::download_add,
            library::downloads::download_retry,
            library::downloads::download_remove,
            library::downloads::editing::download_editor_detail,
            library::downloads::editing::download_editor_save,
            library::downloads::editing::download_editor_bulk_prepare,
            library::downloads::editing::download_editor_bulk_apply,
            library::downloads::editing::download_editor_undo,
            library::downloads::editing::download_editor_suggestions,
            library::downloads::transfer::download_import,
            library::downloads::transfer::library_trash,
            library::downloads::transfer::download_settings,
            browser::open_youtube,
            editor_window::open_track_editor,
            editor_window::close_track_editor,
            editor_window::editor_selection,
            editor_window::editor_drag,
            editor_window::editor_focus,
            library::editor::editor_reveal,
            library::editor::editor_open_source,
            library::editor::player_track,
            library::editor::player_cover,
            library::editor::player_queue,
            library::editor::editor_detail,
            library::editor::editor_save,
            library::editor::editor_history,
            library::editor::editor_restore,
            library::editor::editor_undo,
            library::editor::editor_suggestions,
            library::editor::editor_recent,
            library::entities::entity_list,
            library::entities::entity_detail,
            library::history::history_commits,
            library::history::history_changes,
            library::history::history_conflicts,
            library::history::actions::history_prepare_restore,
            library::history::actions::history_prepare_conflict,
            library::history::actions::history_apply,
            library::library_status,
            library::library_set_folder,
            library::library_tracks,
            library::listing::library_index,
            library::listing::library_rows,
            library::editor::bulk::editor_bulk_prepare,
            library::editor::bulk::editor_bulk_apply,
            library::flags::library_likes,
            library::flags::library_set_liked,
            library::flags::library_record_play,
            library::library_accept_file,
        ])
        .run(tauri::generate_context!())
        .expect("HUTCH 실행 실패");
}
