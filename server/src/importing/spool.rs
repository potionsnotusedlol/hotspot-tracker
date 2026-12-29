//! Prepared rows on disk, so that `COPY` never needs a second query on its busy connection.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;

use uuid::Uuid;

use crate::importing::mapper::MappedRecord;
use crate::importing::stages::RowSource;

/// Rows are written first and then read once. The temporary file is removed on drop.
pub struct PreparedRows {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    reader: Option<BufReader<File>>,
    remaining: u64,
}

impl PreparedRows {
    pub fn new() -> anyhow::Result<Self> {
        let path = std::env::temp_dir().join(format!("wifi-{}.rows", Uuid::new_v4().simple()));
        let file = File::options().write(true).create_new(true).open(&path)?;
        Ok(Self {
            path,
            writer: Some(BufWriter::new(file)),
            reader: None,
            remaining: 0,
        })
    }

    pub fn add(&mut self, row: &MappedRecord) -> anyhow::Result<()> {
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("The rows are being read already"))?;
        writer.write_all(&row.number.to_le_bytes())?;
        writer.write_all(&row.source_line.to_le_bytes())?;
        writer.write_all(&u64::try_from(row.values.len())?.to_le_bytes())?;
        for (key, value) in &row.values {
            for text in [key, value] {
                writer.write_all(&u64::try_from(text.len())?.to_le_bytes())?;
                writer.write_all(text.as_bytes())?;
            }
        }
        self.remaining += 1;
        Ok(())
    }
}

fn number(reader: &mut impl Read) -> anyhow::Result<u64> {
    let mut bytes = [0; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn text(reader: &mut impl Read) -> anyhow::Result<String> {
    let mut bytes = vec![0; usize::try_from(number(reader)?)?];
    reader.read_exact(&mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

impl RowSource for PreparedRows {
    fn next_row(&mut self) -> anyhow::Result<Option<MappedRecord>> {
        if self.remaining == 0 {
            return Ok(None);
        }
        if let Some(mut writer) = self.writer.take() {
            writer.flush()?;
            self.reader = Some(BufReader::new(File::open(&self.path)?));
        }
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("The prepared rows cannot be read"))?;
        let record = number(reader)?;
        let source_line = number(reader)?;
        let width = number(reader)?;
        let mut values = Vec::new();
        for _ in 0..width {
            values.push((text(reader)?, text(reader)?));
        }
        self.remaining -= 1;
        Ok(Some(MappedRecord {
            number: record,
            source_line,
            values,
        }))
    }
}

impl Drop for PreparedRows {
    fn drop(&mut self) {
        // Closed before the removal, which some systems require.
        self.writer = None;
        self.reader = None;
        if let Err(error) = std::fs::remove_file(&self.path) {
            tracing::warn!(%error, "a temporary file of an import was not removed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_come_back_in_order_and_the_file_is_removed() {
        let rows = [1, 2].map(|n| MappedRecord {
            number: n,
            source_line: n + 2,
            values: vec![
                ("name".into(), format!("Точка {n}\n")),
                ("address".into(), String::new()),
            ],
        });
        let mut spool = PreparedRows::new().unwrap();
        let path = spool.path.clone();
        for row in &rows {
            spool.add(row).unwrap();
        }
        assert_eq!(spool.next_row().unwrap().as_ref(), Some(&rows[0]));
        assert!(spool.add(&rows[0]).is_err());
        assert_eq!(spool.next_row().unwrap().as_ref(), Some(&rows[1]));
        assert_eq!(spool.next_row().unwrap(), None);
        drop(spool);
        assert!(!path.exists());
        assert_eq!(PreparedRows::new().unwrap().next_row().unwrap(), None);
    }
}
