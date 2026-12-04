//! 오디오 속성과 태그를 읽는다. 원본 파일을 수정하지 않는다.
use lofty::{
    config::ParseOptions,
    file::{AudioFile, TaggedFileExt},
    prelude::Accessor,
    probe::Probe,
    tag::ItemKey,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub title: String,
    #[serde(default)]
    pub source_url: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub description: String,
    pub duration_ms: u64,
}
/// 표시 문자열과 별도로 개별 참여자를 배열로 직렬화한다. 기존 DB 문자열도 읽을 수 있다.
pub fn artists(text: &str) -> Vec<String> {
 let mut parts=Vec::new();
 for name in text.split([';', '\0']).map(str::trim).filter(|v|!v.is_empty()) {
  if !parts.iter().any(|v|v==name) {parts.push(name.to_owned());}
 }
 parts
}
impl Serialize for Metadata {
 fn serialize<S:serde::Serializer>(&self, serializer:S)->Result<S::Ok,S::Error>{
  use serde::ser::SerializeStruct;
  let mut s=serializer.serialize_struct("Metadata",11)?;
  s.serialize_field("title",&self.title)?;s.serialize_field("sourceUrl",&self.source_url)?;
  s.serialize_field("artist",&self.artist)?;s.serialize_field("artists",&artists(&self.artist))?;
  s.serialize_field("album",&self.album)?;s.serialize_field("albumArtist",&self.album_artist)?;
  s.serialize_field("albumArtists",&artists(&self.album_artist))?;
  s.serialize_field("year",&self.year)?;s.serialize_field("trackNumber",&self.track_number)?;
  s.serialize_field("description",&self.description)?;s.serialize_field("durationMs",&self.duration_ms)?;s.end()
 }
}
pub fn read(path: &Path) -> Result<Metadata, String> {
    let audio = Probe::open(path)
        .map_err(|e| e.to_string())?
        .guess_file_type()
        .map_err(|e| e.to_string())?
        .options(ParseOptions::new().read_cover_art(false))
        .read()
        .map_err(|e| e.to_string())?;
    let mut result = Metadata {
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        duration_ms: audio.properties().duration().as_millis() as u64,
        ..Default::default()
    };
    if let Some(tag) = audio.primary_tag().or_else(|| audio.first_tag()) {
        result.title = tag
            .title()
            .map(|v| v.into_owned())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(result.title);
        result.artist = tag
            .get_strings(ItemKey::TrackArtist)
            .collect::<Vec<_>>()
            .join("; ");
        if result.artist.is_empty() {
            result.artist = tag.artist().map(|v| v.into_owned()).unwrap_or_default();
        }
        result.album = tag.album().map(|v| v.into_owned()).unwrap_or_default();
        result.album_artist = tag
            .get_strings(ItemKey::AlbumArtist)
            .collect::<Vec<_>>()
            .join("; ");
        result.year = tag.date().map(|date| u32::from(date.year));
        result.track_number = tag.track();
        result.source_url = tag
            .get_locators(ItemKey::AudioSourceUrl).next().or_else(||tag.get_string(ItemKey::AudioSourceUrl))
            .unwrap_or_default()
            .into();
        result.description = tag.get_string(ItemKey::Comment).unwrap_or_default().into();
    }
    result.artist=artists(&result.artist).join("; ");
    result.album_artist=artists(&result.album_artist).join("; ");
    Ok(result)
}

/// 필드별 3-way 비교. 서로 다른 필드를 고친 경우는 병합하고 같은 필드 충돌만 남긴다.
pub fn merge(db: &Metadata, base: &Metadata, fs: &Metadata) -> (Metadata, bool) {
    let mut result = db.clone();
    let mut conflict = false;
    macro_rules! field {
        ($name:ident) => {
            if db.$name == base.$name || db.$name == fs.$name {
                result.$name = fs.$name.clone();
            } else if fs.$name != base.$name {
                conflict = true;
            }
        };
    }
    field!(title);
    field!(source_url);
    field!(artist);
    field!(album);
    field!(album_artist);
    field!(year);
    field!(track_number);
    field!(description);
    result.duration_ms = fs.duration_ms;
    (result, conflict)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merges_independent_changes_and_keeps_real_conflicts() {
        let base = Metadata {
            title: "old".into(),
            ..Default::default()
        };
        let mut db = base.clone();
        db.artist = "DB artist".into();
        let mut fs = base.clone();
        fs.title = "file title".into();
        let (value, conflict) = merge(&db, &base, &fs);
        assert!(!conflict);
        assert_eq!(value.artist, "DB artist");
        assert_eq!(value.title, "file title");
        db.title = "DB title".into();
        let (value, conflict) = merge(&db, &base, &fs);
        assert!(conflict);
        assert_eq!(value.title, "DB title");
    }
}
