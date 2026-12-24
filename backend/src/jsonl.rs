use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const TAIL_BYTES: u64 = 2_097_152;

/// Read the last `TAIL_BYTES` of a JSONL file and parse complete lines.
/// Invalid JSON lines are skipped. The first partial line after a seek is dropped.
pub fn read_jsonl_tail(path: &Path) -> Vec<Value> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let Ok(size) = file.seek(SeekFrom::End(0)) else {
        return Vec::new();
    };
    let start = size.saturating_sub(TAIL_BYTES);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if file.take(TAIL_BYTES).read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    parse_jsonl_bytes(&buf, start > 0)
}

pub fn parse_jsonl_bytes(buf: &[u8], drop_first_partial: bool) -> Vec<Value> {
    let text = String::from_utf8_lossy(buf);
    let mut lines = text.lines();
    if drop_first_partial {
        let _ = lines.next();
    }
    lines
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect()
}

pub fn read_first_json(path: &Path) -> Option<Value> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.by_ref().take(1_048_576).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next()?;
    serde_json::from_str(line).ok()
}

#[cfg(test)]
mod tests {
    use super::parse_jsonl_bytes;

    #[test]
    fn skips_invalid_json_and_keeps_objects() {
        let raw = b"{\"ok\":true}\nnot-json\n{\"n\":2}\n";
        let rows = parse_jsonl_bytes(raw, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["ok"], true);
        assert_eq!(rows[1]["n"], 2);
    }

    #[test]
    fn drops_partial_first_line_after_seek() {
        let raw = b"partial\n{\"keep\":1}\n";
        let rows = parse_jsonl_bytes(raw, true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["keep"], 1);
    }
}
