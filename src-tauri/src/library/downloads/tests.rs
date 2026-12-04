//! 외부 네트워크 없이 임시 MP3와 SQLite로 주문 순서·편입·복구를 검증한다.
use super::*;
pub(super) fn fixture() -> (PathBuf, Library, PathBuf) {
    let (dir, service, _) = editor::tests::fixture();
    service
        .core
        .db
        .lock()
        .unwrap()
        .execute_batch(include_str!("schema.sql"))
        .unwrap();
    let staging = dir.join(".hutch-downloads");
    std::fs::create_dir_all(&staging).unwrap();
    (dir, service, staging)
}
pub(super) fn block(service: &Library, created: i64) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    service.core.db.lock().unwrap().execute("INSERT INTO download_blocks(id,created,url,title,state)VALUES(?1,?2,?1,'검토 블록','open')",params![id,created]).unwrap();
    id
}
pub(super) fn item(
    service: &Library,
    staging: &Path,
    block: &str,
    pos: usize,
    name: &str,
) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    let folder = staging_folder(staging, block, &id).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let source = Path::new(&service.core.root().unwrap().unwrap()).join("test.mp3");
    let path = folder.join("audio.mp3");
    std::fs::copy(source, &path).unwrap();
    let mut meta = serde_json::to_value(metadata::read(&path).unwrap()).unwrap();
    meta["title"] = json!(format!("음악 {pos}"));
    meta["artist"] = json!("가수 A; 가수 B");
    meta["album"] = json!("앨범");
    meta["albumArtist"] = json!("가수 A");
    meta["year"] = json!(2026);
    meta["trackNumber"] = json!(pos);
    meta["sourceUrl"] = json!("https://www.youtube.com/watch?v=abcdefghijk");
    service.core.db.lock().unwrap().execute("INSERT INTO download_items(id,block_id,position,video_id,url,file_name,state,progress,path,metadata)VALUES(?1,?2,?3,'abcdefghijk','https://www.youtube.com/watch?v=abcdefghijk',?4,'ready',1,?5,?6)",params![id,block,pos,name,path.to_string_lossy(),meta.to_string()]).unwrap();
    id
}
pub(super) fn clean(dir: PathBuf, service: Library) {
    drop(service);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn restart_preserves_blocks_order_and_drafts() {
    let (dir, service, staging) = fixture();
    let b = block(&service, 1);
    let id = item(&service, &staging, &b, 1, "음악.mp3");
    let path = dir.join("test.db");
    service
        .core
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE download_blocks SET state='reading-playlist' WHERE id=?1",
            [&b],
        )
        .unwrap();
    service.core.db.lock().unwrap().execute("UPDATE download_items SET metadata=json_set(metadata,'$.artist','직접 입력한 가수') WHERE id=?1",[&id]).unwrap();
    drop(service);
    let core = Core::open(&path).unwrap();
    let db = core.db.lock().unwrap();
    recover(&db).unwrap();
    assert_eq!(
        db.query_row("SELECT state FROM download_blocks", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "queued-playlist"
    );
    assert_eq!(
        db.query_row(
            "SELECT json_extract(metadata,'$.artist') FROM download_items",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "직접 입력한 가수"
    );
    drop(db);
    drop(core);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn only_head_block_is_editable() {
    let (dir, service, staging) = fixture();
    let first = block(&service, 1);
    let second = block(&service, 2);
    let a = item(&service, &staging, &first, 1, "첫 곡.mp3");
    let b = item(&service, &staging, &second, 1, "다음 곡.mp3");
    assert!(editing::detail(&service, &a).is_ok());
    assert!(editing::detail(&service, &b).is_err());
    assert!(transfer::import_into(&service, &staging, &second, true, |_, _| {}).is_err());
    assert_eq!(list(&service).unwrap().len(), 2);
    clean(dir, service);
}
#[test]
fn draft_edits_do_not_touch_audio_and_keep_multi_artists() {
    let (dir, service, staging) = fixture();
    let b = block(&service, 1);
    let id = item(&service, &staging, &b, 1, "음악.mp3");
    let before = editing::detail(&service, &id).unwrap();
    let path = before["track"]["path"].as_str().unwrap();
    let bytes = std::fs::read(path).unwrap();
    let result = editing::save(
        &service,
        editor::Edit {
            id: id.clone(),
            field: "artist".into(),
            value: json!("A; B; A"),
            expected: json!("가수 A; 가수 B"),
            commit_id: "draft".into(),
        },
    )
    .unwrap();
    assert_eq!(result["track"]["metadata"]["artist"], "A; B");
    assert_eq!(result["track"]["metadata"]["artists"], json!(["A", "B"]));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert!(
        result["track"]["fileName"]
            .as_str()
            .unwrap()
            .contains("A; B")
    );
    clean(dir, service);
}
#[test]
fn ingest_keeps_playlist_positions_and_video_id_duplicates() {
    let (dir, service, _) = fixture();
    let b = block(&service, 1);
    let root = service.core.root().unwrap().unwrap();
    {
        let db = service.core.db.lock().unwrap();
        db.execute("UPDATE tracks SET metadata=json_set(metadata,'$.sourceUrl','https://youtu.be/aaaaaaaaaaa?t=20') WHERE root=?1",[root]).unwrap();
    }
    worker::ingest(&service,&b,json!({"title":"재생목록","entries":[{"id":"bbbbbbbbbbb","title":"첫 곡"},{"id":"aaaaaaaaaaa","title":"기존 곡"},{"id":"bbbbbbbbbbb","title":"중복 곡"},{"id":"ccccccccccc","title":"마지막 곡"}]})).unwrap();
    let rows = list(&service).unwrap();
    let items = &rows[0].items;
    assert_eq!(
        items.iter().map(|i| i.position).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert_eq!(
        items.iter().map(|i| i.state.as_str()).collect::<Vec<_>>(),
        vec!["queued", "duplicate", "duplicate", "queued"]
    );
    service
        .core
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE download_items SET state='ready' WHERE position=4",
            [],
        )
        .unwrap();
    assert_eq!(list(&service).unwrap()[0].items[3].position, 4);
    clean(dir, service);
}
#[test]
fn cancelled_block_drops_only_queue_data() {
    let (dir, service, staging) = fixture();
    let a = block(&service, 1);
    let b = block(&service, 2);
    item(&service, &staging, &a, 1, "첫 곡.mp3");
    item(&service, &staging, &b, 1, "다음 곡.mp3");
    {
        let db = service.core.db.lock().unwrap();
        forget_block(&db, &a).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM download_items", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    assert_eq!(list(&service).unwrap()[0].id, b);
    clean(dir, service);
}
#[test]
fn video_id_normalizes_url_shapes_and_rejects_fake_hosts() {
    for url in [
        "https://youtu.be/abcdefghijk?t=3",
        "https://www.youtube.com/watch?v=abcdefghijk&list=PL123",
        "https://music.youtube.com/watch?v=abcdefghijk",
        "https://youtube.com/shorts/abcdefghijk",
    ] {
        assert_eq!(video_id(url), Some("abcdefghijk".into()));
    }
    for url in [
        "https://youtube.com.evil.test/watch?v=abcdefghijk",
        "https://user@youtube.com/watch?v=abcdefghijk",
        "file:///tmp/abcdefghijk",
        "https://youtu.be/short",
    ] {
        assert!(video_id(url).is_none());
    }
}

#[test]
fn download_progress_does_not_invalidate_fs_scan_revision() {
    let (dir, service, staging) = fixture();
    let b = block(&service, 1);
    let id = item(&service, &staging, &b, 1, "음악.mp3");
    let db = service.core.db.lock().unwrap();
    let revision = |db: &Connection| {
        db.query_row(
            "SELECT CAST(value AS INTEGER) FROM settings WHERE key='track_revision'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    let before = revision(&db);
    for i in 0..100 {
        db.execute(
            "UPDATE download_items SET progress=?1 WHERE id=?2",
            params![i as f64 / 100., id],
        )
        .unwrap();
    }
    assert_eq!(revision(&db), before);
    db.execute("UPDATE tracks SET missing=missing", []).unwrap();
    assert!(revision(&db) > before);
    drop(db);
    clean(dir, service);
}
