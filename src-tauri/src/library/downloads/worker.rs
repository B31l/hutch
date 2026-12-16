//! 외부 도구는 셸 없이 인자로 실행한다. 완료 순서와 관계없이 DB 순번은 바꾸지 않는다.
use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};
fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}
pub(super) fn tool(service: &Library, name: &str) -> Result<PathBuf, String> {
    let configured: Option<String> = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT value FROM settings WHERE key=?1",
            [format!("tool:{name}")],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if let Some(path) = configured.filter(|v| !v.is_empty()) {
        if Path::new(&path).is_file() {
            return Ok(path.into());
        }
    }
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let p = dir.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(format!(
        "{name}를 찾지 못했습니다. 환경설정 → 다운로드에서 실행 파일을 선택해 주세요."
    ))
}
pub(super) fn run(app: tauri::AppHandle) {
    loop {
        let result = (|| -> Result<(), String> {
            let service = app.state::<Library>();
            let _operation=service.core.operation.lock().map_err(err)?;
            crate::updates::ensure_writable()?;
            let next:Option<(String,String,String)>=service.core.db.lock().map_err(err)?.query_row("SELECT id,url,state FROM download_blocks WHERE state IN ('queued','queued-playlist') ORDER BY created,rowid LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
            if let Some((id, url, state)) = next {
                let playlist = state == "queued-playlist";
                service
                    .core
                    .db
                    .lock()
                    .map_err(err)?
                    .execute(
                        "UPDATE download_blocks SET state=?1 WHERE id=?2",
                        params![
                            if playlist {
                                "reading-playlist"
                            } else {
                                "reading"
                            },
                            id
                        ],
                    )
                    .map_err(err)?;
                emit(&app);
                drop(_operation); // 네트워크 조회 중에는 메타데이터 편집을 막지 않는다.
                if let Err(e) = enumerate(&app, &id, &url, playlist) {
                    service
                        .core
                        .db
                        .lock()
                        .map_err(err)?
                        .execute(
                            "UPDATE download_blocks SET state=?1,error=?2 WHERE id=?3",
                            params![
                                if playlist {
                                    "failed-playlist"
                                } else {
                                    "failed"
                                },
                                e,
                                id
                            ],
                        )
                        .map_err(err)?;
                    emit(&app);
                }
                return Ok(());
            }
            if super::process::space(&app.state::<Downloads>().root)? < 256 * 1024 * 1024 {
                let changed=service.core.db.lock().map_err(err)?.execute("UPDATE download_blocks SET error='디스크 여유 공간이 부족합니다. 다운로드를 일시 중단합니다.' WHERE state='open' AND error!='디스크 여유 공간이 부족합니다. 다운로드를 일시 중단합니다.'",[]).map_err(err)?;
                if changed > 0 {
                    emit(&app);
                }
                return Err("디스크 여유 공간 부족".into());
            } else {
                service.core.db.lock().map_err(err)?.execute("UPDATE download_blocks SET error='' WHERE state='open' AND error='디스크 여유 공간이 부족합니다. 다운로드를 일시 중단합니다.'",[]).map_err(err)?;
            }
            if app.state::<Downloads>().active.load(Ordering::SeqCst) == 0 {
                cleanup(&app)?;
            }
            while app.state::<Downloads>().active.load(Ordering::SeqCst) < 4 {
                let next:Option<String>=service.core.db.lock().map_err(err)?.query_row("SELECT i.id FROM download_items i JOIN download_blocks b ON b.id=i.block_id WHERE i.state='queued' AND b.state='open' ORDER BY b.created,b.rowid,i.position LIMIT 1",[],|r|r.get(0)).optional().map_err(err)?;
                let Some(id) = next else { break };
                service.core.db.lock().map_err(err)?.execute("UPDATE download_items SET state='downloading',progress=0.05,error='' WHERE id=?1 AND state='queued'",[&id]).map_err(err)?;
                app.state::<Downloads>()
                    .active
                    .fetch_add(1, Ordering::SeqCst);
                let handle = app.clone();
                std::thread::spawn(move || {
                    let result = download(&handle, &id);
                    if let Err(e) = result {
                        if let Ok(db) = handle.state::<Library>().core.db.lock() {
                            let _=db.execute("UPDATE download_items SET state='failed',error=?1 WHERE id=?2 AND state NOT IN ('removed','imported')",params![e,id]);
                        }
                    }
                    handle
                        .state::<Downloads>()
                        .active
                        .fetch_sub(1, Ordering::SeqCst);
                    emit(&handle);
                });
            }
            Ok(())
        })();
        if result.is_err() {
            std::thread::sleep(Duration::from_secs(2));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}
fn enumerate(app: &tauri::AppHandle, block: &str, url: &str, playlist: bool) -> Result<(), String> {
    let service = app.state::<Library>();
    let program = super::tools::ensure(app)?;
    let mut probe = command(&program);
    super::tools::configure_runtime(&service, &mut probe, &program);
    let mut probe = probe
        .args([
            "--ignore-config",
            "--flat-playlist",
            "--dump-single-json",
            "--skip-download",
            "--ignore-errors",
            "--no-warnings",
            "--socket-timeout",
            "15",
            if playlist {
                "--yes-playlist"
            } else {
                "--no-playlist"
            },
            "--",
            url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let _job = super::process::Job::attach(&mut probe)?;
    let output = probe.wait_with_output().map_err(err)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .chars()
            .take(1200)
            .collect());
    }
    let info: Value = serde_json::from_slice(&output.stdout).map_err(err)?;
    ingest(&service, block, info)?;
    emit(app);
    Ok(())
}
pub(super) fn ingest(service: &Library, block: &str, info: Value) -> Result<(), String> {
    let entries = info["entries"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![info.clone()]);
    if entries.is_empty() {
        return Err("재생목록에서 영상을 찾지 못했습니다.".into());
    }
    let title = info["title"].as_str().unwrap_or("다운로드");
    let root = service.core.root()?.unwrap_or_default();
    let mut db = service.core.db.lock().map_err(err)?;
    if !db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM download_blocks WHERE id=?1)",
            [block],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)?
    {
        return Ok(());
    }
    let existing = {
        let mut stmt=db.prepare("SELECT json_extract(metadata,'$.sourceUrl') FROM tracks WHERE root=?1 AND missing=0").map_err(err)?;
        stmt.query_map([root], |r| r.get::<_, Option<String>>(0))
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?
            .into_iter()
            .flatten()
            .filter_map(|v| video_id(&v))
            .collect::<HashSet<_>>()
    };
    let tx = db.transaction().map_err(err)?;
    let mut added = 0;
    for (pos, entry) in entries.into_iter().enumerate() {
        let id = entry["id"].as_str().unwrap_or_default();
        if id.len() != 11
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            let meta = json!({"title":"영상 정보 없음","artist":"","album":"","albumArtist":"","year":null,"trackNumber":null,"description":"","sourceUrl":"","durationMs":0});
            tx.execute("INSERT INTO download_items(id,block_id,position,video_id,url,file_name,state,metadata,error)VALUES(?1,?2,?3,'','',?4,'unavailable',?5,'영상 ID를 읽지 못했습니다. 이 항목을 제외해 주세요.')",params![uuid::Uuid::new_v4().to_string(),block,pos+1,format!("영상 정보 없음 {}.mp3",pos+1),meta.to_string()]).map_err(err)?;
            added += 1;
            continue;
        }
        let url = format!("https://www.youtube.com/watch?v={id}");
        let name = entry["track"]
            .as_str()
            .or_else(|| entry["title"].as_str())
            .unwrap_or("음악");
        let meta = json!({"title":name,"artist":entry["artist"].as_str().unwrap_or_default(),"album":entry["album"].as_str().unwrap_or_default(),"albumArtist":entry["album_artist"].as_str().unwrap_or_default(),"year":entry["release_year"].as_u64(),"trackNumber":entry["track_number"].as_u64(),"description":"","sourceUrl":url,"durationMs":(entry["duration"].as_f64().unwrap_or(0.)*1000.) as u64});
        let duplicate=existing.contains(id)||tx.query_row("SELECT EXISTS(SELECT 1 FROM download_items WHERE video_id=?1 AND state!='removed')",[id],|r|r.get::<_,bool>(0)).map_err(err)?;
        tx.execute("INSERT INTO download_items(id,block_id,position,video_id,url,file_name,state,metadata,error)VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![uuid::Uuid::new_v4().to_string(),block,pos+1,id,url,format!("{}.mp3",file_name(&meta)),if duplicate{"duplicate"}else{"queued"},meta.to_string(),if duplicate{"동일한 영상 ID가 라이브러리 또는 대기열에 있습니다."}else{""}]).map_err(err)?;
        added += 1;
    }
    if added == 0 {
        return Err("다운로드 가능한 영상 ID가 없습니다.".into());
    }
    tx.execute(
        "UPDATE download_blocks SET title=?1,state='open',error='' WHERE id=?2",
        params![title, block],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    drop(db);
    Ok(())
}
fn progress(app: &tauri::AppHandle, id: &str, state: &str, value: f64) {
    if let Ok(db) = app.state::<Library>().core.db.lock() {
        let _=db.execute("UPDATE download_items SET state=?1,progress=MAX(progress,?2) WHERE id=?3 AND state IN ('downloading','converting')",params![state,value,id]);
    }
    emit(app);
}
fn download(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let service = app.state::<Library>();
    let (block, url): (String, String) = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT block_id,url FROM download_items WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    let ffmpeg = tool(&service, "ffmpeg")?;
    let dir = folder(app, &block, id)?.join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir_all(&dir).map_err(err)?;
    let bitrate: u32 = service
        .core
        .db
        .lock()
        .map_err(err)?
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM settings WHERE key='download:bitrate'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(256);
    let error_path = dir.join("process.log");
    let output = dir.join("audio.%(ext)s");
    let program = tool(&service, "yt-dlp")?;
    let mut download_command = command(&program);
    super::tools::configure_runtime(&service, &mut download_command, &program);
    let mut child = download_command
        .args([
            "--ignore-config",
            "--no-playlist",
            "--no-simulate",
            "--newline",
            "--no-warnings",
            "--socket-timeout",
            "15",
            "--retries",
            "2",
            "--fragment-retries",
            "2",
            "--extract-audio",
            "--audio-format",
            "mp3",
            "--audio-quality",
            &format!(
                "{}K",
                if [192, 256, 320].contains(&bitrate) {
                    bitrate
                } else {
                    256
                }
            ),
            "--ffmpeg-location",
            &ffmpeg.to_string_lossy(),
            "--write-info-json",
            "--write-thumbnail",
            "--convert-thumbnails",
            "png",
            "--embed-thumbnail",
            "--embed-metadata",
            "--progress-template",
            "download:HUTCH:%(progress._percent_str)s",
            "--progress-template",
            "postprocess:HUTCH_POST",
            "-o",
            &output.to_string_lossy(),
            "--",
            &url,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::from(
            std::fs::File::create(&error_path).map_err(err)?,
        ))
        .spawn()
        .map_err(err)?;
    let _job = super::process::Job::attach(&mut child)?;
    if let Some(stdout) = child.stdout.take() {
        let mut last = 0.;
        for line in BufReader::new(stdout).lines() {
            let line = line.map_err(err)?;
            if let Some(text) = line.strip_prefix("HUTCH:") {
                if let Ok(p) = text.trim().trim_end_matches('%').parse::<f64>() {
                    let value = 0.1 + 0.75 * p.clamp(0., 100.) / 100.;
                    if value - last >= 0.02 {
                        last = value;
                        progress(app, id, "downloading", value);
                    }
                }
            } else if line.starts_with("HUTCH_POST") {
                progress(app, id, "converting", 0.9);
            }
        }
    }
    let status = child.wait().map_err(err)?;
    if !status.success() {
        let text = std::fs::read_to_string(&error_path).unwrap_or_default();
        return Err(if text.trim().is_empty() {
            "다운로드에 실패했습니다.".into()
        } else {
            text.chars()
                .rev()
                .take(1200)
                .collect::<String>()
                .chars()
                .rev()
                .collect()
        });
    }
    let path = dir.join("audio.mp3");
    let actual = metadata::read(&path)?;
    let cover = editor::cover(&path)?;
    let _op = service.core.operation.lock().map_err(err)?;
    crate::updates::ensure_writable()?;
    let (mut meta, edited, state): (Value, Value, String) = {
        let db = service.core.db.lock().map_err(err)?;
        let row: Option<(String, String, String)> = db
            .query_row(
                "SELECT metadata,edited,state FROM download_items WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        let Some((m, e, s)) = row else {
            let _ = std::fs::remove_dir_all(&dir);
            return Ok(());
        };
        (
            serde_json::from_str(&m).map_err(err)?,
            serde_json::from_str(&e).map_err(err)?,
            s,
        )
    };
    if state == "removed" {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(());
    }
    let actual = serde_json::to_value(actual).map_err(err)?;
    let info: Value = std::fs::read(dir.join("audio.info.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or(Value::Null);
    // 업로더나 재생목록 이름을 아티스트·앨범으로 확정하지 않는다.
    for (field, key) in [
        ("title", "track"),
        ("artist", "artist"),
        ("album", "album"),
        ("albumArtist", "album_artist"),
        ("year", "release_year"),
        ("trackNumber", "track_number"),
    ] {
        if edited.as_array().is_some_and(|v| v.contains(&json!(field))) {
            continue;
        }
        let value = &info[key];
        if !value.is_null()
            && value.as_str().is_none_or(|s| !s.trim().is_empty())
            && (field == "title"
                || meta[field].is_null()
                || meta[field].as_str().is_some_and(str::is_empty))
        {
            meta[field] = value.clone();
        }
    }
    meta["durationMs"] = actual["durationMs"].clone();
    if !edited
        .as_array()
        .is_some_and(|v| v.contains(&json!("sourceUrl")))
    {
        meta["sourceUrl"] = json!(url);
    }
    let file_name = if edited
        .as_array()
        .is_some_and(|v| v.contains(&json!("fileName")))
    {
        None
    } else {
        Some(format!("{}.mp3", super::file_name(&meta)))
    };
    service.core.db.lock().map_err(err)?.execute("UPDATE download_items SET state='ready',progress=1,path=?1,metadata=?2,cover=CASE WHEN instr(edited,'\"cover\"')>0 THEN cover ELSE ?3 END,file_name=COALESCE(?4,file_name),error='' WHERE id=?5 AND state!='removed'",params![path.to_string_lossy(),meta.to_string(),cover,file_name,id]).map_err(err)?;
    Ok(())
}

fn cleanup(app: &tauri::AppHandle) -> Result<(), String> {
    let root = &app.state::<Downloads>().root;
    for entry in std::fs::read_dir(root).map_err(err)? {
        let entry = entry.map_err(err)?;
        if !entry.file_type().map_err(err)?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if uuid::Uuid::parse_str(&name).is_err() {
            continue;
        }
        let exists: bool = app
            .state::<Library>()
            .core
            .db
            .lock()
            .map_err(err)?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM download_blocks WHERE id=?1)",
                [&name],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !exists {
            let path = entry.path();
            let resolved = path.canonicalize().map_err(err)?;
            let parent = root.canonicalize().map_err(err)?;
            if resolved.starts_with(parent) {
                let _ = std::fs::remove_dir_all(path);
            }
        }
    }
    Ok(())
}
