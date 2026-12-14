use rusqlite::{params, Connection};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Image,
}

/// Which items the list shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Filter {
    #[default]
    All,
    Text,
    Images,
    Starred,
}

/// A row for the list. Only a short preview of the text is loaded, never the whole thing,
/// so a huge copied document doesn't sit in memory.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub kind: Kind,
    /// First `PREVIEW_CHARS` characters of the text (empty for images).
    pub preview: String,
    pub starred: bool,
    /// Last time this content was copied (unix millis).
    pub time: i64,
    /// Full text length in characters.
    pub chars: i64,
    /// Number of line breaks + 1.
    pub lines: i64,
    /// Image size in pixels (0 for text, or if unknown).
    pub width: i64,
    pub height: i64,
}

pub const PREVIEW_CHARS: i64 = 800;
/// Longest side of the thumbnail stored with each image.
pub const THUMB_PX: u32 = 128;

pub struct Store {
    conn: Connection,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

struct ImageRow<'a> {
    png: &'a [u8],
    thumb: Option<Vec<u8>>,
    width: i64,
    height: i64,
}

fn make_thumb(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    img.thumbnail(THUMB_PX, THUMB_PX)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Escape `%`, `_` and `\` so search text is matched literally.
fn like_escape(q: &str) -> String {
    let mut s = String::with_capacity(q.len());
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        // WAL lets the watcher thread and the UI use separate connections.
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=2000;
             CREATE TABLE IF NOT EXISTS items(
               id INTEGER PRIMARY KEY,
               hash TEXT UNIQUE NOT NULL,
               kind INTEGER NOT NULL,
               text TEXT,
               image BLOB,
               starred INTEGER NOT NULL DEFAULT 0,
               time INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS items_time ON items(time);",
        )?;
        // v0.3: small thumbnail + pixel size stored next to each image.
        for col in ["thumb BLOB", "width INTEGER NOT NULL DEFAULT 0", "height INTEGER NOT NULL DEFAULT 0"] {
            let name = col.split(' ').next().unwrap_or_default();
            let exists = conn
                .prepare("SELECT 1 FROM pragma_table_info('items') WHERE name=?1")?
                .exists([name])?;
            if !exists {
                conn.execute_batch(&format!("ALTER TABLE items ADD COLUMN {col}"))?;
            }
        }
        Ok(Self { conn })
    }

    // Insert, or just bump the timestamp when the same content already exists.
    fn upsert(&self, hash: &str, kind: i64, text: Option<&str>, image: Option<&ImageRow>) -> rusqlite::Result<()> {
        let changed = self.conn.execute("UPDATE items SET time=?1 WHERE hash=?2", params![now_ms(), hash])?;
        if changed == 0 {
            self.conn.execute(
                "INSERT INTO items(hash,kind,text,image,thumb,width,height,time) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    hash,
                    kind,
                    text,
                    image.map(|i| i.png),
                    image.and_then(|i| i.thumb.as_deref()),
                    image.map_or(0, |i| i.width),
                    image.map_or(0, |i| i.height),
                    now_ms()
                ],
            )?;
        }
        Ok(())
    }

    pub fn add_text(&self, text: &str) -> rusqlite::Result<()> {
        if text.trim().is_empty() {
            return Ok(());
        }
        self.upsert(&format!("{:x}", md5::compute(text)), 0, Some(text), None)
    }

    pub fn add_image(&self, png: &[u8]) -> rusqlite::Result<()> {
        let decoded = image::load_from_memory(png).ok();
        let row = ImageRow {
            png,
            thumb: decoded.as_ref().and_then(make_thumb),
            width: decoded.as_ref().map_or(0, |d| d.width() as i64),
            height: decoded.as_ref().map_or(0, |d| d.height() as i64),
        };
        self.upsert(&format!("{:x}", md5::compute(png)), 1, None, Some(&row))
    }

fn filter_args(query: &str, filter: Filter) -> (String, i64, i64) {
        let q = like_escape(query.trim());
        let (kind, starred) = match filter {
            Filter::All => (-1, 0),
            Filter::Text => (0, 0),
            Filter::Images => (1, 0),
            Filter::Starred => (-1, 1),
        };
        (q, kind, starred)
    }

    /// One page of rows, newest first. `query` matches text (case-insensitive for ASCII).
    pub fn page(&self, query: &str, filter: Filter, offset: usize, limit: usize) -> rusqlite::Result<Vec<Item>> {
        let (q, kind, starred) = Self::filter_args(query, filter);
        let mut st = self.conn.prepare_cached(
            "SELECT id, kind, substr(text,1,?5), starred, time,
                    COALESCE(length(text),0),
                    COALESCE(length(text)-length(replace(text,char(10),''))+1,0),
                    width, height
             FROM items
             WHERE (?1='' OR text LIKE '%'||?1||'%' ESCAPE '\\')
               AND (?2=-1 OR kind=?2)
               AND (?3=0 OR starred=1)
             ORDER BY time DESC LIMIT ?4 OFFSET ?6",
        )?;
        let rows = st.query_map(params![q, kind, starred, limit as i64, PREVIEW_CHARS, offset as i64], |r| {
            Ok(Item {
                id: r.get(0)?,
                kind: if r.get::<_, i64>(1)? == 1 { Kind::Image } else { Kind::Text },
                preview: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                starred: r.get::<_, i64>(3)? == 1,
                time: r.get(4)?,
                chars: r.get(5)?,
                lines: r.get(6)?,
                width: r.get(7)?,
                height: r.get(8)?,
            })
        })?;
        rows.collect()
    }

    /// How many rows match `query` + `filter`.
    pub fn count_matching(&self, query: &str, filter: Filter) -> rusqlite::Result<usize> {
        let (q, kind, starred) = Self::filter_args(query, filter);
        self.conn.query_row(
            "SELECT COUNT(*) FROM items
             WHERE (?1='' OR text LIKE '%'||?1||'%' ESCAPE '\\')
               AND (?2=-1 OR kind=?2)
               AND (?3=0 OR starred=1)",
            params![q, kind, starred],
            |r| r.get::<_, i64>(0).map(|n| n as usize),
        )
    }

    /// The full text of one item (only read when it is copied).
    pub fn text(&self, id: i64) -> rusqlite::Result<String> {
        self.conn.query_row("SELECT COALESCE(text,'') FROM items WHERE id=?1", [id], |r| r.get(0))
    }

    /// Small PNG thumbnail; made (and saved) on first use for images stored by older versions.
    pub fn thumb(&self, id: i64) -> rusqlite::Result<Option<Vec<u8>>> {
        let t: Option<Vec<u8>> = self.conn.query_row("SELECT thumb FROM items WHERE id=?1", [id], |r| r.get(0))?;
        if t.is_some() {
            return Ok(t);
        }
        let Some(img) = image::load_from_memory(&self.image(id)?).ok() else { return Ok(None) };
        let t = make_thumb(&img);
        self.conn.execute(
            "UPDATE items SET thumb=?1, width=?2, height=?3 WHERE id=?4",
            params![t, img.width() as i64, img.height() as i64, id],
        )?;
        Ok(t)
    }

    /// Total number of stored items.
    pub fn count(&self) -> rusqlite::Result<i64> {
        self.conn.query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
    }

    /// Cheap change marker: (row count, newest time, starred count).
    pub fn version(&self) -> rusqlite::Result<(i64, i64, i64)> {
        self.conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(time),0), COALESCE(SUM(starred),0) FROM items",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    pub fn image(&self, id: i64) -> rusqlite::Result<Vec<u8>> {
        self.conn.query_row("SELECT image FROM items WHERE id=?1", [id], |r| r.get(0))
    }

    pub fn set_star(&self, id: i64, on: bool) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE items SET starred=?1 WHERE id=?2", params![on as i64, id])?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM items WHERE id=?1", [id])?;
        Ok(())
    }

    /// Remove everything that is not starred.
    pub fn clear(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM items WHERE starred=0", [])?;
        Ok(())
    }

    /// Demo seeding only: back-date a text item.
    pub fn debug_set_time(&self, text: &str, time: i64) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE items SET time=?1 WHERE text=?2", params![time, text])?;
        Ok(())
    }

    /// Demo seeding only: back-date the most recently inserted row.
    pub fn debug_set_latest_time(&self, time: i64) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE items SET time=?1 WHERE id=(SELECT MAX(id) FROM items)", [time])?;
        Ok(())
    }

    /// Keep only the newest `keep` unstarred items.
    pub fn trim(&self, keep: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM items WHERE starred=0 AND id NOT IN
             (SELECT id FROM items WHERE starred=0 ORDER BY time DESC LIMIT ?1)",
            [keep],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }

    fn pause() {
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    #[test]
    fn dedupe_and_bump() {
        let s = mem();
        s.add_text("a").unwrap();
        pause();
        s.add_text("b").unwrap();
        pause();
        s.add_text("a").unwrap(); // duplicate -> moves to top, no new row
        let l = s.page("", Filter::All, 0, 10).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].preview, "a");
        assert!(l[0].time >= l[1].time);
    }

    #[test]
    fn search_star_clear_trim() {
        let s = mem();
        for t in ["apple", "banana", "cherry"] {
            s.add_text(t).unwrap();
            pause();
        }
        assert_eq!(s.page("AN", Filter::All, 0, 10).unwrap().len(), 1, "case-insensitive");
        let id = s.page("apple", Filter::All, 0, 10).unwrap()[0].id;
        s.set_star(id, true).unwrap();
        assert_eq!(s.page("", Filter::Starred, 0, 10).unwrap().len(), 1);
        s.trim(1).unwrap(); // keeps starred + newest 1 unstarred
        assert_eq!(s.count().unwrap(), 2);
        s.clear().unwrap();
        let left = s.page("", Filter::All, 0, 10).unwrap();
        assert_eq!(left.len(), 1);
        assert!(left[0].starred);
    }

    #[test]
    fn search_is_literal() {
        let s = mem();
        s.add_text("100% done").unwrap();
        s.add_text("100 done").unwrap();
        s.add_text("a_b").unwrap();
        s.add_text("axb").unwrap();
        assert_eq!(s.page("100%", Filter::All, 0, 10).unwrap().len(), 1);
        assert_eq!(s.page("a_b", Filter::All, 0, 10).unwrap().len(), 1);
    }

    #[test]
    fn paging_and_meta() {
        let s = mem();
        for i in 0..25 {
            s.add_text(&format!("item {i}\nsecond line")).unwrap();
            s.debug_set_time(&format!("item {i}\nsecond line"), 1000 + i).unwrap();
        }
        assert_eq!(s.count_matching("", Filter::All).unwrap(), 25);
        assert_eq!(s.count_matching("item 1", Filter::All).unwrap(), 11); // 1, 10..19
        let p = s.page("", Filter::All, 20, 10).unwrap();
        assert_eq!(p.len(), 5);
        assert_eq!(p[0].preview, "item 4\nsecond line");
        assert_eq!(p[0].lines, 2);
        assert_eq!(p[0].chars, 18);
        let long = "x".repeat(5000);
        s.add_text(&long).unwrap();
        let top = &s.page("", Filter::All, 0, 1).unwrap()[0];
        assert_eq!(top.preview.len(), PREVIEW_CHARS as usize);
        assert_eq!(top.chars, 5000);
        assert_eq!(s.text(top.id).unwrap().len(), 5000);
    }

    #[test]
    fn real_image_gets_thumb() {
        let s = mem();
        let img = image::RgbaImage::from_pixel(600, 300, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        s.add_image(&png).unwrap();
        let it = &s.page("", Filter::Images, 0, 10).unwrap()[0];
        assert_eq!((it.width, it.height), (600, 300));
        let t = image::load_from_memory(&s.thumb(it.id).unwrap().unwrap()).unwrap();
        assert_eq!((t.width(), t.height()), (128, 64));
    }

    #[test]
    fn kind_filters_and_images() {
        let s = mem();
        s.add_text("hello").unwrap();
        s.add_image(&[1, 2, 3]).unwrap();
        assert_eq!(s.page("", Filter::Text, 0, 10).unwrap().len(), 1);
        let imgs = s.page("", Filter::Images, 0, 10).unwrap();
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].kind, Kind::Image);
        assert_eq!(s.image(imgs[0].id).unwrap(), vec![1, 2, 3]);
        let v1 = s.version().unwrap();
        s.delete(imgs[0].id).unwrap();
        assert_ne!(v1, s.version().unwrap());
        assert_eq!(s.page("", Filter::Images, 0, 10).unwrap().len(), 0);
    }
}
