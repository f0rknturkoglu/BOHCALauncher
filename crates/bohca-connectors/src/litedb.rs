//! Reads the files of LiteDB 4, in which Playnite keeps its library. Nothing is ever written.
//!
//! A file is a row of pages of 4096 bytes. The first one describes the file. Pages of data hold
//! documents in BSON; one that does not fit has its bytes in a chain of other pages. Pages of
//! indexes are not needed, because everything is read.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value};
use time::OffsetDateTime;

const PAGE: usize = 4096;
/// Number, kind, the pages before and after, count of entries, free bytes, 8 unused ones.
const HEAD: usize = 25;
const MARK: &[u8] = b"** This is a LiteDB file **";
const VERSION: u8 = 7;
const NO_PAGE: u32 = u32::MAX;
const COLLECTION: u8 = 2;
const DATA: u8 = 4;
const EXTEND: u8 = 5;
/// Documents within documents. Playnite needs three.
const DEEPEST: u32 = 32;

pub struct Documents {
    pub all: Vec<Value>,
    /// How many more there should be, by the own count of the file.
    pub missing: u64,
}

/// The program that wrote the file was stopped in the middle of it.
#[derive(Debug)]
pub struct Interrupted;
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the last change to the file was not finished")
    }
}
impl std::error::Error for Interrupted {}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count).context("too short")?;
        self.0 = rest;
        Ok(taken)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into()?)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.array()?))
    }
    /// Text with its length in front.
    fn text(&mut self) -> Result<&'a [u8]> {
        let length = self.u32()? as usize;
        self.take(length)
    }
    /// Text up to a zero.
    fn name(&mut self) -> Result<String> {
        let end = self.0.iter().position(|b| *b == 0).context("no end")?;
        let name = String::from_utf8_lossy(self.take(end)?).into_owned();
        self.take(1)?;
        Ok(name)
    }
}

/// .NET writes the first three parts of an id with their bytes the other way round.
fn guid(b: [u8; 16]) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        hex(&[b[3], b[2], b[1], b[0]]),
        hex(&[b[5], b[4]]),
        hex(&[b[7], b[6]]),
        hex(&b[8..10]),
        hex(&b[10..])
    )
}

fn decimal(b: [u8; 16]) -> Option<f64> {
    let part = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let number = f64::from(part(0))
        + f64::from(part(4)) * 2f64.powi(32)
        + f64::from(part(8)) * 2f64.powi(64);
    let scale = i32::try_from((part(12) >> 16) & 0xff).ok()?;
    let sign = if part(12) >> 31 == 1 { -1.0 } else { 1.0 };
    Some(sign * number / 10f64.powi(scale))
}

fn date(milliseconds: i64) -> Value {
    let Ok(at) = OffsetDateTime::from_unix_timestamp(milliseconds.div_euclid(1000)) else {
        return Value::Null;
    };
    let (hour, minute, second) = at.to_hms();
    format!("{}T{hour:02}:{minute:02}:{second:02}Z", at.date()).into()
}

/// The names and values of a document or a list.
fn entries(reader: &mut Reader, depth: u32) -> Result<Vec<(String, Value)>> {
    ensure!(depth < DEEPEST, "too deep");
    let length = reader.u32()? as usize;
    // The length counts itself and the zero at the end.
    let mut inner = Reader(reader.take(length.checked_sub(4).context("length")?)?);
    let mut found = Vec::new();
    loop {
        let kind = inner.byte()?;
        if kind == 0 {
            return Ok(found);
        }
        let name = inner.name()?;
        let value = match kind {
            0x01 => f64::from_le_bytes(inner.array()?).into(),
            0x02 => {
                let text = inner.text()?;
                String::from_utf8_lossy(text.strip_suffix(&[0]).unwrap_or(text)).into()
            }
            0x03 => Value::Object(entries(&mut inner, depth + 1)?.into_iter().collect()),
            0x04 => {
                let list = entries(&mut inner, depth + 1)?;
                list.into_iter().map(|(_, value)| value).collect()
            }
            0x05 => {
                let length = inner.u32()? as usize;
                let kind = inner.byte()?;
                let bytes = inner.take(length)?;
                match <[u8; 16]>::try_from(bytes) {
                    Ok(id) if kind == 4 => guid(id).into(),
                    _ => Value::Null,
                }
            }
            0x07 => {
                inner.take(12)?;
                Value::Null
            }
            0x08 => (inner.byte()? != 0).into(),
            0x09 => date(inner.i64()?),
            0x0a | 0x7f | 0xff => Value::Null,
            0x10 => i32::from_le_bytes(inner.array()?).into(),
            0x12 => inner.i64()?.into(),
            0x13 => decimal(inner.array()?).map_or(Value::Null, Value::from),
            _ => bail!("unknown kind {kind:#x}"),
        };
        found.push((name, value));
    }
}

struct File<'a>(&'a [u8]);

impl<'a> File<'a> {
    fn page(&self, number: u32) -> Result<&'a [u8]> {
        let from = number as usize * PAGE;
        self.0.get(from..from + PAGE).context("no such page")
    }

    /// A document that did not fit into its page.
    fn rest(&self, mut number: u32) -> Result<Vec<u8>> {
        let mut all = Vec::new();
        while number != NO_PAGE {
            // A chain that leads back to itself would never end.
            ensure!(all.len() <= self.0.len(), "endless");
            let mut page = Reader(self.page(number)?);
            page.take(4)?;
            ensure!(page.byte()? == EXTEND, "wrong page");
            page.take(4)?;
            number = page.u32()?;
            let length = usize::from(page.u16()?);
            ensure!(length > 0, "empty page");
            page.take(10)?;
            all.extend_from_slice(page.take(length)?);
        }
        Ok(all)
    }
}

fn document(bytes: &[u8]) -> Result<Value> {
    let map: Map<String, Value> = entries(&mut Reader(bytes), 0)?.into_iter().collect();
    Ok(Value::Object(map))
}

/// Everything that is kept in a file.
pub fn documents(bytes: &[u8]) -> Result<Documents> {
    let file = File(bytes);
    let first = file.page(0)?;
    let mut header = Reader(&first[HEAD..]);
    ensure!(header.take(MARK.len())? == MARK, "no LiteDB 4 file");
    ensure!(header.byte()? == VERSION, "another version of LiteDB");
    header.take(2 + 4)?;
    let last = header.u32()?;
    header.take(2)?;
    ensure!(header.take(20)?.iter().all(|b| *b == 0), "has a password");
    if first[PAGE - 1] != 0 {
        return Err(Interrupted.into());
    }
    let mut all = Vec::new();
    let mut counted = 0;
    // What follows the last page are leftovers of earlier changes.
    for number in 1..=last {
        let mut page = Reader(file.page(number)?);
        page.take(4)?;
        let kind = page.byte()?;
        page.take(8)?;
        let count = page.u16()?;
        page.take(10)?;
        match kind {
            COLLECTION => {
                page.text()?;
                counted += u64::from_le_bytes(page.array()?);
            }
            DATA => {
                for _ in 0..count {
                    page.take(2)?;
                    let (rest, length) = (page.u32()?, page.u16()?);
                    let here = page.take(usize::from(length))?;
                    // One broken document is no reason to lose the others.
                    let read = if rest == NO_PAGE {
                        document(here)
                    } else {
                        file.rest(rest).and_then(|bytes| document(&bytes))
                    };
                    all.extend(read.ok());
                }
            }
            _ => {}
        }
    }
    let missing = counted.saturating_sub(all.len() as u64);
    Ok(Documents { all, missing })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn element(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
        [&[kind][..], name.as_bytes(), &[0], value].concat()
    }
    fn wrapped(elements: &[Vec<u8>]) -> Vec<u8> {
        let inner = elements.concat();
        let length = inner.len() as u32 + 5;
        [&length.to_le_bytes()[..], &inner, &[0]].concat()
    }
    fn text(name: &str, value: &str) -> Vec<u8> {
        let length = (value.len() as u32 + 1).to_le_bytes();
        element(2, name, &[&length[..], value.as_bytes(), &[0]].concat())
    }
    fn id(name: &str, number: u8) -> Vec<u8> {
        element(5, name, &[&[16, 0, 0, 0, 4][..], &[number; 16]].concat())
    }
    pub fn nameless(number: u8) -> Vec<u8> {
        wrapped(&[id("_id", number)])
    }
    fn page(number: u32, kind: u8, next: u32, count: u16, content: &[u8]) -> Vec<u8> {
        let mut page = [
            &number.to_le_bytes()[..],
            &[kind],
            &NO_PAGE.to_le_bytes(),
            &next.to_le_bytes(),
            &count.to_le_bytes(),
            &[0; 10],
            content,
        ]
        .concat();
        assert!(page.len() <= PAGE);
        page.resize(PAGE, 0);
        page
    }
    /// A file with these documents, every one in pages of its own, as LiteDB keeps large ones.
    pub fn file(documents: &[Vec<u8>]) -> Vec<u8> {
        let name = [&4u32.to_le_bytes()[..], b"Game"].concat();
        let count = (documents.len() as u64).to_le_bytes();
        let mut pages = vec![page(
            1,
            COLLECTION,
            NO_PAGE,
            1,
            &[&name[..], &count].concat(),
        )];
        for document in documents {
            let here = pages.len() as u32 + 1;
            let block = [&[0, 0][..], &(here + 1).to_le_bytes(), &[0, 0]].concat();
            pages.push(page(here, DATA, NO_PAGE, 1, &block));
            let chunks: Vec<_> = document.chunks(PAGE - HEAD).collect();
            for (n, chunk) in chunks.iter().enumerate() {
                let number = pages.len() as u32 + 1;
                let next = if n + 1 < chunks.len() {
                    number + 1
                } else {
                    NO_PAGE
                };
                pages.push(page(number, EXTEND, next, chunk.len() as u16, chunk));
            }
        }
        let last = (pages.len() as u32).to_le_bytes();
        let header = [
            MARK,
            &[VERSION, 0, 0, 255, 255, 255, 255],
            &last,
            &[0; 38],
            &[0],
        ]
        .concat();
        [vec![page(0, 1, NO_PAGE, 1, &header)], pages]
            .concat()
            .concat()
    }

    #[test]
    fn every_kind_of_value_is_read() -> Result<()> {
        let inner = wrapped(&[text("0", "a"), text("1", "b")]);
        let bytes = wrapped(&[
            id("_id", 0x11),
            text("Name", &"ü".repeat(5000)),
            element(4, "List", &inner),
            element(8, "Yes", &[1]),
            element(9, "At", &1_778_051_289_000i64.to_le_bytes()),
            element(0x10, "Small", &(-7i32).to_le_bytes()),
            element(0x12, "Large", &5_000_000_000i64.to_le_bytes()),
            element(1, "Half", &0.5f64.to_le_bytes()),
            element(
                0x13,
                "Price",
                &[&[125, 0, 0, 0][..], &[0; 10], &[2, 0]].concat(),
            ),
            element(0x0a, "None", &[]),
        ]);
        let found = documents(&file(&[bytes.clone(), bytes]))?;
        assert_eq!((found.all.len(), found.missing), (2, 0));
        let one = &found.all[1];
        assert_eq!(one["_id"], "11111111-1111-1111-1111-111111111111");
        assert_eq!(one["Name"].as_str().map(str::len), Some(10_000));
        assert_eq!(one["List"], serde_json::json!(["a", "b"]));
        assert_eq!(one["Yes"], true);
        assert_eq!(one["At"], "2026-05-06T07:08:09Z");
        assert_eq!(
            (&one["Small"], &one["Large"]),
            (&(-7).into(), &5_000_000_000i64.into())
        );
        assert_eq!((&one["Half"], &one["Price"]), (&0.5.into(), &1.25.into()));
        assert!(one["None"].is_null());
        Ok(())
    }

    #[test]
    fn a_damaged_file_gives_an_error_or_what_is_left() -> Result<()> {
        let whole = file(&[
            wrapped(&[text("Name", "One")]),
            wrapped(&[text("Name", "Two")]),
        ]);
        assert!(documents(&[]).is_err());
        assert!(documents(&whole[..PAGE * 3]).is_err());
        let mut other = whole.clone();
        other[HEAD + MARK.len()] = 8;
        assert!(documents(&other).is_err());
        let mut interrupted = whole.clone();
        interrupted[PAGE - 1] = 1;
        assert!(documents(&interrupted).is_err_and(|e| e.is::<Interrupted>()));
        // The second document: a kind of value that does not exist, then a chain in a circle.
        let mut broken = whole.clone();
        broken[PAGE * 5 + HEAD + 4] = 0x66;
        let mut circle = whole.clone();
        circle[PAGE * 5 + 9..PAGE * 5 + 13].copy_from_slice(&5u32.to_le_bytes());
        for bytes in [broken, circle] {
            let found = documents(&bytes)?;
            assert_eq!((found.all.len(), found.missing), (1, 1));
            assert_eq!(found.all[0]["Name"], "One");
        }
        // Whatever byte is wrong, it ends and does not panic.
        for at in (0..whole.len()).step_by(7) {
            let mut bytes = whole.clone();
            bytes[at] ^= 0xff;
            let _ = documents(&bytes);
        }
        Ok(())
    }
}
