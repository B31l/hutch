"""합성 DB로 제목순 조회 최적화를 재현한다. 실사용 DB는 읽지 않는다."""
from pathlib import Path
import sqlite3,json,time,statistics
r=Path(__file__).resolve().parents[1];db=sqlite3.connect(':memory:');db.executescript((r/'src-tauri/src/library/schema.sql').read_text(encoding='utf8'))
db.executemany('INSERT INTO tracks(id,root,path,identity,size,modified,metadata,base) VALUES(?,?,?,?,1,1,?,?)',((str(i),'qa',f'qa/{i}.mp3',str(i),json.dumps({'title':f'Track {50000-i:05}','description':'x'*300}), '{}')for i in range(50000)))
base="SELECT t.id,t.path,t.metadata,t.conflict,t.read_error FROM tracks t LEFT JOIN track_flags f ON f.track_id=t.id WHERE t.root=?1 AND t.missing=0 AND (?4='all' OR (?4='liked' AND f.liked=1) OR (?4='recent' AND f.last_played IS NOT NULL)) AND (?2='' OR instr(lower(metadata),lower(?2))>0 OR instr(lower(path),lower(?2))>0) ORDER BY CASE WHEN ?4='recent' THEN f.last_played END DESC,lower(json_extract(metadata,'$.title')),path LIMIT 201 OFFSET ?3"
def measure(sql):
 times=[]
 for _ in range(12):
  start=time.perf_counter();rows=db.execute(sql,{'1':'qa','2':'','3':0,'4':'all'}).fetchall();times.append((time.perf_counter()-start)*1000)
 return round(statistics.median(times),3),rows
before,rows=measure(base)
db.execute("CREATE INDEX IF NOT EXISTS tracks_list_order ON tracks(root,missing,lower(json_extract(metadata,'$.title')),path)")
after,newrows=measure(base.replace("CASE WHEN ?4='recent' THEN f.last_played END DESC,",''));assert rows==newrows
print(json.dumps({'tracks':50000,'first201_before_ms':before,'first201_after_ms':after,'same_rows':True}))
