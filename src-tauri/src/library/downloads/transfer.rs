//! 편입은 전체 사전검사 후 임시 MP3에 태그를 기록·검증한다. 대상 파일은 절대로 덮어쓰지 않는다.
use super::*;
#[cfg(windows)]
pub(super) fn trash(path: &Path) -> Result<(), String> {
    use base64::Engine;
    use std::os::windows::process::CommandExt;
    let encoded =
        base64::engine::general_purpose::STANDARD.encode(path.to_string_lossy().as_bytes());
    let method = if path.is_dir() {
        "DeleteDirectory"
    } else {
        "DeleteFile"
    };
    let script = format!(
        "$ErrorActionPreference='Stop';Add-Type -AssemblyName Microsoft.VisualBasic;$p=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{encoded}'));[Microsoft.VisualBasic.FileIO.FileSystem]::{method}($p,[Microsoft.VisualBasic.FileIO.UIOption]::OnlyErrorDialogs,[Microsoft.VisualBasic.FileIO.RecycleOption]::SendToRecycleBin)"
    );
    let bytes = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &base64::engine::general_purpose::STANDARD.encode(bytes),
        ])
        .creation_flags(0x08000000)
        .output()
        .map_err(err)?;
    if !out.status.success() {
        return Err("휴지통으로 이동하지 못했습니다. 파일을 유지합니다.".into());
    }
    Ok(())
}
#[cfg(not(windows))]
pub(super) fn trash(_path: &Path) -> Result<(), String> {
    Err("현재 휴지통 이동은 Windows에서 지원합니다.".into())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    done: usize,
    total: usize,
    error: String,
    missing: usize,
}
#[tauri::command]
pub async fn download_import(
    app: tauri::AppHandle,
    block_id: String,
    allow_missing: bool,
) -> Result<ImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || import(&app, &block_id, allow_missing))
        .await
        .map_err(err)?
}
fn import(
    app: &tauri::AppHandle,
    block: &str,
    allow_missing: bool,
) -> Result<ImportResult, String> {
    use tauri::Emitter;
    let result = import_into(
        &app.state::<Library>(),
        &app.state::<Downloads>().root,
        block,
        allow_missing,
        |done, total| {
            let _ = app.emit(
                "hutch-download-import-progress",
                json!({"blockId":block,"done":done,"total":total}),
            );
        },
    );
    emit(app);
    result
}
pub(super) fn import_into(
    service: &Library,
    staging: &Path,
    block: &str,
    allow_missing: bool,
    progress: impl Fn(usize, usize),
) -> Result<ImportResult, String> {
    let _op = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    let root = service.core.root()?.ok_or("음악 폴더를 연결해 주세요.")?;
    if !Path::new(&root).is_dir() {
        return Err("음악 폴더에 접근할 수 없습니다.".into());
    }
    let items = {
        let db = service.core.db.lock().map_err(err)?;
        if editing_first(&db)? != block {
            return Err("현재 블록만 편입할 수 있습니다.".into());
        }
        let mut stmt=db.prepare("SELECT id,file_name,path,target,metadata,cover,state FROM download_items WHERE block_id=?1 AND state NOT IN ('removed','imported') ORDER BY position").map_err(err)?;
        stmt.query_map([block], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?
    };
    let total = items.len();
    let mut names = HashSet::new();
    let mut absent = 0;
    for (_, name, path, target, text, cover, state) in &items {
        if !["ready", "moving"].contains(&state.as_str()) || !Path::new(path).is_file() {
            return Err("다운로드 실패·중복·대기 항목을 먼저 처리해 주세요.".into());
        }
        if sanitize(name.trim_end_matches(".mp3")) + ".mp3" != *name {
            return Err("파일명을 확인해 주세요.".into());
        }
        if !names.insert(name.to_lowercase()) {
            return Err(format!("블록 안에서 파일명이 중복됩니다: {name}"));
        }
        let destination = Path::new(&root).join(name);
        if destination.exists() && !(state == "moving" && Path::new(target) == destination) {
            return Err(format!("같은 이름의 파일이 있습니다: {name}"));
        }
        absent += usize::from(
            missing(
                &serde_json::from_str::<Value>(text).map_err(err)?,
                cover.is_some(),
            ) > 0,
        );
    }
    if absent > 0 && !allow_missing {
        return Ok(ImportResult {
            done: 0,
            total,
            error: String::new(),
            missing: absent,
        });
    }
    let commit = uuid::Uuid::new_v4().to_string();
    let mut done = 0;
    let mut failure = String::new();
    for (id, name, path, target, text, cover, state) in items {
        let result = (|| -> Result<(), String> {
            let meta: Value = serde_json::from_str(&text).map_err(err)?;
            let destination = Path::new(&root).join(&name);
            let temp = Path::new(&root).join(format!(".hutch-import-{}.tmp", uuid::Uuid::new_v4()));
            let result = (|| -> Result<(), String> {
                if !(state == "moving" && Path::new(&target) == destination && destination.exists())
                {
                    std::fs::copy(&path, &temp).map_err(err)?;
                    let hash = editor::audio_hash(Path::new(&path))?;
                    for f in [
                        "title",
                        "artist",
                        "sourceUrl",
                        "description",
                        "album",
                        "albumArtist",
                        "year",
                        "trackNumber",
                    ] {
                        editor::write_tag(&temp, f, &meta[f])?;
                    }
                    editor::write_tag(&temp, "cover", &json!(cover))?;
                    if editor::audio_hash(&temp)? != hash {
                        return Err("오디오 검증 실패: 임시 원본을 유지합니다.".into());
                    }
                    verify(&temp, &meta, &cover)?;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .open(&temp)
                        .map_err(err)?
                        .sync_all()
                        .map_err(err)?;
                    service
                        .core
                        .db
                        .lock()
                        .map_err(err)?
                        .execute(
                            "UPDATE download_items SET state='moving',target=?1 WHERE id=?2",
                            params![destination.to_string_lossy(), id],
                        )
                        .map_err(err)?;
                    // 같은 폴더에서 덮어쓰기 없는 원자적 이동을 하므로 중단돼도 완성된 파일만 노출된다.
                    if let Err(e) = move_no_replace(&temp, &destination) {
                        service
                            .core
                            .db
                            .lock()
                            .map_err(err)?
                            .execute(
                                "UPDATE download_items SET state='ready',target='' WHERE id=?1",
                                [&id],
                            )
                            .map_err(err)?;
                        return Err(format!("파일 편입 실패(기존 파일은 유지): {e}"));
                    }
                } else {
                    if editor::audio_hash(&destination)? != editor::audio_hash(Path::new(&path))? {
                        return Err(
                            "이전 편입 파일이 변경되었습니다. 수동 확인이 필요합니다.".into()
                        );
                    }
                    verify(&destination, &meta, &cover)?;
                }
                let data = metadata::read(&destination)?;
                let m = std::fs::metadata(&destination).map_err(err)?;
                let mut db = service.core.db.lock().map_err(err)?;
                let tx = db.transaction().map_err(err)?;
                tx.execute("INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base)VALUES(?1,?2,?3,?4,?5,?6,?7,?7) ON CONFLICT(id)DO NOTHING",params![id,root,destination.to_string_lossy(),identity::file_id(&destination)?,m.len(),stamp(&m),serde_json::to_string(&data).map_err(err)?]).map_err(err)?;
                editor::log(
                    &tx,
                    &commit,
                    &id,
                    "다운로드 편입",
                    &json!({}),
                    &json!({"등록":name}),
                    "완료",
                )?;
                tx.execute(
                    "UPDATE download_items SET state='imported',error='' WHERE id=?1",
                    [&id],
                )
                .map_err(err)?;
                tx.commit().map_err(err)?;
                Ok(())
            })();
            if temp.exists() {
                let _ = std::fs::remove_file(&temp);
            }
            result?;
            // DB와 대상 파일 확인이 끝난 후에만 임시 파일을 제거한다.
            if let Ok(dir) = staging_folder(staging, block, &id) {
                let _ = std::fs::remove_dir_all(dir);
            }
            Ok(())
        })();
        if let Err(e) = result {
            failure = format!("{name}: {e}");
            break;
        }
        done += 1;
        progress(done, total);
    }
    if failure.is_empty() {
        let mut db = service.core.db.lock().map_err(err)?;
        let tx = db.transaction().map_err(err)?;
        tx.execute("DELETE FROM download_edits WHERE item_id IN(SELECT id FROM download_items WHERE block_id=?1)",[block]).map_err(err)?;
        tx.execute("DELETE FROM download_items WHERE block_id=?1", [block])
            .map_err(err)?;
        tx.execute("DELETE FROM download_blocks WHERE id=?1", [block])
            .map_err(err)?;
        tx.commit().map_err(err)?;
    }
    let _ = service.wake.try_send(());
    let mut status = service.status()?;
    status.changed = done;
    status.phase = "idle".into();
    (service.publish)(status);
    Ok(ImportResult {
        done,
        total,
        error: failure,
        missing: 0,
    })
}
fn editing_first(db: &Connection) -> Result<String, String> {
    db.query_row(
        "SELECT id FROM download_blocks ORDER BY created,rowid LIMIT 1",
        [],
        |r| r.get(0),
    )
    .map_err(err)
}
fn verify(path: &Path, expected: &Value, cover: &Option<String>) -> Result<(), String> {
    let actual = serde_json::to_value(metadata::read(path)?).map_err(err)?;
    for field in [
        "title",
        "artist",
        "sourceUrl",
        "description",
        "album",
        "albumArtist",
        "year",
        "trackNumber",
    ] {
        if field == "title" && expected[field] == json!("") {
            continue;
        }
        if actual[field] != expected[field] {
            return Err(format!(
                "ID3 검증 실패: {field} ({:?} / {:?})",
                actual[field], expected[field]
            ));
        }
    }
    if editor::cover(path)? != *cover {
        return Err("커버 검증 실패".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn library_trash(app: tauri::AppHandle, ids: Vec<String>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let service = app.state::<Library>();
        let _op = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
        let mut done = 0;
        for id in ids {
            let row = editor::stored(&service, &id)?;
            trash(Path::new(&row.path))?;
            service
                .core
                .db
                .lock()
                .map_err(err)?
                .execute("UPDATE tracks SET missing=1 WHERE id=?1", [id])
                .map_err(err)?;
            done += 1;
        }
        let _ = service.wake.try_send(());
        let mut status = service.status()?;
        status.changed = done;
        (service.publish)(status);
        Ok(done)
    })
    .await
    .map_err(err)?
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    bitrate: u32,
    yt_dlp: String,
    ffmpeg: String,
}
#[tauri::command]
pub async fn download_settings(
    app: tauri::AppHandle,
    bitrate: Option<u32>,
    yt_dlp: Option<String>,
    ffmpeg: Option<String>,
) -> Result<Settings, String> {
    tauri::async_runtime::spawn_blocking(move||{let service=app.state::<Library>();{let db=service.core.db.lock().map_err(err)?;if let Some(n)=bitrate{if ![192,256,320].contains(&n){return Err("지원하지 않는 비트레이트입니다.".into())}db.execute("INSERT INTO settings(key,value)VALUES('download:bitrate',?1)ON CONFLICT(key)DO UPDATE SET value=excluded.value",[n.to_string()]).map_err(err)?;}for(name,path)in [("yt-dlp",yt_dlp),("ffmpeg",ffmpeg)]{if let Some(path)=path{if !Path::new(&path).is_file(){return Err("실행 파일을 확인해 주세요.".into())}db.execute("INSERT INTO settings(key,value)VALUES(?1,?2)ON CONFLICT(key)DO UPDATE SET value=excluded.value",params![format!("tool:{name}"),path]).map_err(err)?;}}}let bitrate=service.core.db.lock().map_err(err)?.query_row("SELECT CAST(value AS INTEGER) FROM settings WHERE key='download:bitrate'",[],|r|r.get(0)).unwrap_or(256);Ok(Settings{bitrate,yt_dlp:worker::tool(&service,"yt-dlp").map(|p|p.to_string_lossy().into()).unwrap_or_default(),ffmpeg:worker::tool(&service,"ffmpeg").map(|p|p.to_string_lossy().into()).unwrap_or_default()})}).await.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::downloads::tests::{block, clean, fixture, item};
    #[test]
    fn incomplete_metadata_needs_confirmation_then_imports_safely() {
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        let id = item(&service, &staging, &b, 1, "편입.mp3");
        let source = editing::detail(&service, &id).unwrap()["track"]["path"]
            .as_str()
            .unwrap()
            .to_string();
        let hash = editor::audio_hash(Path::new(&source)).unwrap();
        let check = import_into(&service, &staging, &b, false, |_, _| {}).unwrap();
        assert_eq!(check.missing, 1);
        assert_eq!(check.done, 0);
        assert!(Path::new(&source).exists());
        let result = import_into(&service, &staging, &b, true, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        assert_eq!(result.done, 1);
        let destination = dir.join("music/편입.mp3");
        assert_eq!(editor::audio_hash(&destination).unwrap(), hash);
        let fs = metadata::read(&destination).unwrap();
        assert_eq!(fs.artist, "가수 A; 가수 B");
        assert_eq!(fs.source_url, "https://www.youtube.com/watch?v=abcdefghijk");
        assert!(!Path::new(&source).exists());
        assert_eq!(list(&service).unwrap().len(), 0);
        let db = service.core.db.lock().unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM tracks WHERE id=?1", [id], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM download_items", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        drop(db);
        assert!(import_into(&service, &staging, &b, true, |_, _| {}).is_err());
        clean(dir, service);
    }
    #[test]
    fn filename_collision_keeps_editing_possible_and_original_intact() {
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        let id = item(&service, &staging, &b, 1, "중복.mp3");
        let destination = dir.join("music/중복.mp3");
        std::fs::write(&destination, b"original user file").unwrap();
        assert!(import_into(&service, &staging, &b, true, |_, _| {}).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), b"original user file");
        editing::save(
            &service,
            editor::Edit {
                id,
                field: "fileName".into(),
                value: json!("새 이름"),
                expected: json!("중복"),
                commit_id: "rename".into(),
            },
        )
        .unwrap();
        let result = import_into(&service, &staging, &b, true, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        assert!(dir.join("music/새 이름.mp3").exists());
        assert_eq!(std::fs::read(destination).unwrap(), b"original user file");
        clean(dir, service);
    }
    #[test]
    fn preflight_stops_whole_block_before_first_file() {
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        item(&service, &staging, &b, 1, "first.mp3");
        item(&service, &staging, &b, 2, "second.mp3");
        std::fs::write(dir.join("music/second.mp3"), b"existing").unwrap();
        assert!(import_into(&service, &staging, &b, true, |_, _| {}).is_err());
        assert!(!dir.join("music/first.mp3").exists());
        assert_eq!(list(&service).unwrap()[0].items.len(), 2);
        clean(dir, service);
    }
    #[test]
    fn partial_import_resumes_without_duplicates_or_overwriting() {
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        let first = item(&service, &staging, &b, 1, "first.mp3");
        let second = item(&service, &staging, &b, 2, "second.mp3");
        let result = import_into(&service, &staging, &b, true, |done, _| {
            if done == 1 {
                std::fs::write(dir.join("music/second.mp3"), b"external collision").unwrap();
            }
        })
        .unwrap();
        assert_eq!(result.done, 1);
        assert!(!result.error.is_empty());
        let rows = list(&service).unwrap();
        assert_eq!(rows[0].items[0].state, "imported");
        assert_eq!(rows[0].items[1].state, "ready");
        editing::save(
            &service,
            editor::Edit {
                id: second,
                field: "fileName".into(),
                value: json!("second-fixed"),
                expected: json!("second"),
                commit_id: "rename".into(),
            },
        )
        .unwrap();
        let result = import_into(&service, &staging, &b, true, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        assert_eq!(result.done, 1);
        assert_eq!(
            std::fs::read(dir.join("music/second.mp3")).unwrap(),
            b"external collision"
        );
        assert_eq!(
            service
                .core
                .db
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM tracks WHERE id=?1", [first], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        clean(dir, service);
    }
    #[test]
    fn interrupted_link_is_verified_and_registered_once() {
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        let id = item(&service, &staging, &b, 1, "resume.mp3");
        let detail = editing::detail(&service, &id).unwrap();
        let meta = &detail["track"]["metadata"];
        let destination = dir.join("music/resume.mp3");
        std::fs::copy(detail["track"]["path"].as_str().unwrap(), &destination).unwrap();
        for f in [
            "title",
            "artist",
            "sourceUrl",
            "description",
            "album",
            "albumArtist",
            "year",
            "trackNumber",
        ] {
            editor::write_tag(&destination, f, &meta[f]).unwrap();
        }
        service
            .core
            .db
            .lock()
            .unwrap()
            .execute(
                "UPDATE download_items SET state='moving',target=?1 WHERE id=?2",
                params![destination.to_string_lossy(), id],
            )
            .unwrap();
        let result = import_into(&service, &staging, &b, true, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        assert_eq!(result.done, 1);
        assert_eq!(
            service
                .core
                .db
                .lock()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM tracks WHERE id=?1", [id], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        clean(dir, service);
    }
    #[cfg(windows)]
    #[test]
    fn recycle_only_a_generated_temporary_file() {
        let path =
            std::env::temp_dir().join(format!("hutch-recycle-test-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&path, b"temporary verification").unwrap();
        trash(&path).unwrap();
        assert!(!path.exists());
    }
}

#[cfg(test)]
mod real_file_tests {
    use super::*;
    use crate::library::downloads::tests::{block, clean, fixture};
    #[test]
    #[ignore = "격리 폴더에 실제 테스트 MP3를 받은 뒤 실행"]
    fn real_downloaded_mp3_import_preserves_audio_cover_and_standard_link() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/hutch-download-network-qa/audio.mp3");
        assert!(source.is_file());
        let hash = editor::audio_hash(&source).unwrap();
        let original_cover = editor::cover(&source).unwrap();
        assert!(original_cover.is_some());
        let (dir, service, staging) = fixture();
        let b = block(&service, 1);
        let id = uuid::Uuid::new_v4().to_string();
        let folder = staging_folder(&staging, &b, &id).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let draft = folder.join("audio.mp3");
        std::fs::copy(&source, &draft).unwrap();
        let mut meta = serde_json::to_value(metadata::read(&draft).unwrap()).unwrap();
        meta["sourceUrl"] = json!("https://www.youtube.com/watch?v=X3Nob_3LHTA");
        service.core.db.lock().unwrap().execute("INSERT INTO download_items(id,block_id,position,video_id,url,file_name,state,progress,path,metadata,cover)VALUES(?1,?2,1,'X3Nob_3LHTA','https://www.youtube.com/watch?v=X3Nob_3LHTA','actual-test.mp3','ready',1,?3,?4,?5)",params![id,b,draft.to_string_lossy(),meta.to_string(),original_cover]).unwrap();
        let result = import_into(&service, &staging, &b, true, |_, _| {}).unwrap();
        assert!(result.error.is_empty(), "{}", result.error);
        let target = dir.join("music/actual-test.mp3");
        assert_eq!(editor::audio_hash(&target).unwrap(), hash);
        assert_eq!(editor::cover(&target).unwrap(), original_cover);
        assert_eq!(
            metadata::read(&target).unwrap().source_url,
            "https://www.youtube.com/watch?v=X3Nob_3LHTA"
        );
        assert!(!draft.exists());
        assert_eq!(editor::audio_hash(&source).unwrap(), hash);
        clean(dir, service);
    }
}

/// Windows에서는 대상이 이미 있으면 실패하는 MoveFileEx(flags=0)를 사용한다. exFAT도 지원한다.
#[cfg(windows)]
fn move_no_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(source: *const u16, target: *const u16, flags: u32) -> i32;
    }
    let a = source
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let b = target
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    unsafe {
        if MoveFileExW(a.as_ptr(), b.as_ptr(), 0) == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn move_no_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    std::fs::hard_link(source, target)?;
    std::fs::remove_file(source)
}
