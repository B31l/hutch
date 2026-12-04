-- 입력 한 번이 하나의 주문 블록이다. 순번은 다운로드 완료 순서와 독립적으로 유지한다.
CREATE TABLE IF NOT EXISTS download_blocks(id TEXT PRIMARY KEY,created INTEGER NOT NULL,url TEXT NOT NULL,title TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'queued',error TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS download_items(id TEXT PRIMARY KEY,block_id TEXT NOT NULL,position INTEGER NOT NULL,video_id TEXT NOT NULL,url TEXT NOT NULL,file_name TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'queued',progress REAL NOT NULL DEFAULT 0,path TEXT NOT NULL DEFAULT '',target TEXT NOT NULL DEFAULT '',metadata TEXT NOT NULL,cover TEXT,edited TEXT NOT NULL DEFAULT '[]',error TEXT NOT NULL DEFAULT '',UNIQUE(block_id,position));
CREATE INDEX IF NOT EXISTS download_order ON download_items(block_id,position);
CREATE TABLE IF NOT EXISTS download_edits(id TEXT PRIMARY KEY,item_id TEXT NOT NULL,session TEXT NOT NULL,field TEXT NOT NULL,before_json TEXT NOT NULL,after_json TEXT NOT NULL,created INTEGER NOT NULL);
