-- HUTCH 로컬 목록. 파일이 없어져도 ID와 메타데이터는 보존한다.
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tracks (
 id TEXT PRIMARY KEY, root TEXT NOT NULL, path TEXT NOT NULL,
 identity TEXT NOT NULL, size INTEGER NOT NULL, modified INTEGER NOT NULL,
 metadata TEXT NOT NULL, base TEXT NOT NULL, conflict TEXT,
 missing INTEGER NOT NULL DEFAULT 0, read_error TEXT,
 UNIQUE(root,path)
);
CREATE INDEX IF NOT EXISTS tracks_root ON tracks(root);
-- 최근 100개 커밋을 보관한다. 복구 역시 새 이력으로 남긴다.
CREATE TABLE IF NOT EXISTS changes (
 id TEXT PRIMARY KEY, commit_id TEXT NOT NULL, track_id TEXT NOT NULL,
 created INTEGER NOT NULL, direction TEXT NOT NULL, before_json TEXT NOT NULL,
 after_json TEXT NOT NULL, state TEXT NOT NULL, error TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS changes_track ON changes(track_id, created);
CREATE TABLE IF NOT EXISTS user_metadata (track_id TEXT PRIMARY KEY, tags TEXT NOT NULL DEFAULT '', relations TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS track_flags(track_id TEXT PRIMARY KEY, liked INTEGER NOT NULL DEFAULT 0, last_played INTEGER);
CREATE INDEX IF NOT EXISTS flags_recent ON track_flags(last_played DESC);
PRAGMA user_version = 3;

-- 제목순 목록·큐 조회를 매번 전체 정렬하지 않는다.
CREATE INDEX IF NOT EXISTS tracks_list_order ON tracks(root,missing,lower(json_extract(metadata,'$.title')),path);

-- 다운로드 진행률 갱신은 FS 검사 재시도를 유발하지 않는다. 트랙 자체 변경만 검사 기준으로 센다.
INSERT OR IGNORE INTO settings(key,value)VALUES('track_revision','0');
CREATE TRIGGER IF NOT EXISTS track_revision_insert AFTER INSERT ON tracks BEGIN UPDATE settings SET value=CAST(value AS INTEGER)+1 WHERE key='track_revision'; END;
CREATE TRIGGER IF NOT EXISTS track_revision_update AFTER UPDATE ON tracks BEGIN UPDATE settings SET value=CAST(value AS INTEGER)+1 WHERE key='track_revision'; END;
CREATE TRIGGER IF NOT EXISTS track_revision_delete AFTER DELETE ON tracks BEGIN UPDATE settings SET value=CAST(value AS INTEGER)+1 WHERE key='track_revision'; END;
