use encoding_rs::WINDOWS_1252;
use serde::Serialize;
use wasm_bindgen::prelude::*;

const CENTRAL: u32 = 0x02014b50;
const U16_MAX: u16 = u16::MAX;
const U32_MAX: u32 = u32::MAX;
const EOCD: u32 = 0x06054b50;
const MAX_ENTRIES: usize = 100_000;
const MAX_DIRECTORY_BYTES: usize = 256 * 1024 * 1024;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Entry {
    path: String,
    uncompressed_size: u64,
    compressed_size: u64,
    compression_method: u16,
    flags: u16,
    crc32: u32,
    local_offset: u64,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct ParsedIndex {
    entry_count: usize,
    total_uncompressed_bytes: u64,
    entries: Vec<Entry>,
}

fn u16_at(b: &[u8], p: usize) -> Result<u16, String> {
    let s = b.get(p..p + 2).ok_or("Truncated ZIP field")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], p: usize) -> Result<u32, String> {
    let s = b.get(p..p + 4).ok_or("Truncated ZIP field")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn zip64_value(extra: &[u8], pos: usize, end: usize, width: usize) -> Result<u64, String> {
    if pos + width > end { return Err("Incomplete ZIP64 extended information".into()); }
    if width == 4 { Ok(u32_at(extra, pos)? as u64) } else {
        let s = extra.get(pos..pos + 8).ok_or("Truncated ZIP64 field")?;
        Ok(u64::from_le_bytes(s.try_into().unwrap()))
    }
}
fn zip64_fields(extra: &[u8], need_u: bool, need_c: bool, need_o: bool, need_d: bool)
    -> Result<(Option<u64>, Option<u64>, Option<u64>, Option<u64>), String> {
    let mut p = 0;
    while p + 4 <= extra.len() {
        let id = u16_at(extra, p)?;
        let len = u16_at(extra, p + 2)? as usize;
        p += 4;
        let end = p.checked_add(len).ok_or("Malformed ZIP extra field")?;
        if end > extra.len() { return Err("Malformed ZIP extra field".into()); }
        if id == 1 {
            let mut q = p;
            let mut read = |needed: bool, width: usize| -> Result<Option<u64>, String> {
                if !needed { return Ok(None); }
                let v = zip64_value(extra, q, end, width)?;
                q += width;
                Ok(Some(v))
            };
            let u = read(need_u, 8)?;
            let c = read(need_c, 8)?;
            let o = read(need_o, 8)?;
            let d = read(need_d, 4)?;
            return Ok((u,c,o,d));
        }
        p = end;
    }
    if need_u || need_c || need_o || need_d { return Err("ZIP64 entry is missing its ZIP64 extra field".into()); }
    Ok((None,None,None,None))
}
fn decode_name(bytes: &[u8], utf8: bool) -> Result<String, String> {
    if utf8 { return String::from_utf8(bytes.to_vec()).map_err(|_| "Archive filename is not valid UTF-8".into()); }
    let (s, _, _) = WINDOWS_1252.decode(bytes);
    Ok(s.into_owned())
}
fn normalize_path(raw: &str) -> Result<Option<String>, String> {
    let replaced = raw.replace('\\', "/");
    let is_directory = replaced.ends_with('/');
    let checked = replaced.trim_end_matches('/');
    if checked.is_empty() || checked.starts_with('/') || checked.as_bytes().get(1) == Some(&b':') || checked.contains('\0') {
        return Err("Archive contains a rooted or invalid entry path".into());
    }
    let parts: Vec<&str> = checked.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|p| *p == "." || *p == ".." || p.contains(':')) {
        return Err("Archive contains an unsafe path traversal entry".into());
    }
    if is_directory { Ok(None) } else { Ok(Some(parts.join("/"))) }
}

fn parse(central: &[u8], archive_size: u64, central_offset: u64, count: u64) -> Result<ParsedIndex, String> {
    if central.len() > MAX_DIRECTORY_BYTES { return Err("ZIP central directory exceeds 256 MiB".into()); }
    if count as usize > MAX_ENTRIES { return Err("Archive contains more than 100000 entries".into()); }
    if central_offset.checked_add(central.len() as u64).filter(|v| *v <= archive_size).is_none() {
        return Err("ZIP central directory extends beyond archive".into());
    }
    let mut cursor = 0usize;
    let mut entries = Vec::with_capacity(count as usize);
    let mut seen = std::collections::HashSet::with_capacity(count as usize);
    let mut total = 0u64;
    for i in 0..count as usize {
        if cursor + 46 > central.len() || u32_at(central, cursor)? != CENTRAL {
            return Err(format!("Malformed ZIP central-directory entry at index {i}"));
        }
        let flags = u16_at(central, cursor + 8)?;
        let method = u16_at(central, cursor + 10)?;
        let crc = u32_at(central, cursor + 16)?;
        let mut compressed = u32_at(central, cursor + 20)? as u64;
        let mut uncompressed = u32_at(central, cursor + 24)? as u64;
        let name_len = u16_at(central, cursor + 28)? as usize;
        let extra_len = u16_at(central, cursor + 30)? as usize;
        let comment_len = u16_at(central, cursor + 32)? as usize;
        let mut disk_start = u16_at(central, cursor + 34)? as u64;
        let mut local_offset = u32_at(central, cursor + 42)? as u64;
        let end = cursor.checked_add(46 + name_len + extra_len + comment_len).ok_or("ZIP entry length overflow")?;
        if end > central.len() { return Err("Truncated ZIP central-directory entry".into()); }
        if flags & 1 != 0 { return Err("Encrypted ZIP entries are not supported".into()); }
        if method != 0 && method != 8 { return Err(format!("Unsupported ZIP compression method {method}")); }
        let raw = decode_name(&central[cursor + 46..cursor + 46 + name_len], flags & 0x800 != 0)?;
        let extra_start = cursor + 46 + name_len;
        let extra = &central[extra_start..extra_start + extra_len];
        let (zu, zc, zo, zd) = zip64_fields(extra, uncompressed == U32_MAX as u64,
            compressed == U32_MAX as u64, local_offset == U32_MAX as u64, disk_start == U16_MAX as u64)?;
        if let Some(v)=zu { uncompressed=v; } if let Some(v)=zc { compressed=v; }
        if let Some(v)=zo { local_offset=v; } if let Some(v)=zd { disk_start=v; }
        if disk_start != 0 { return Err("Multi-disk ZIP entries are not supported".into()); }
        if let Some(path) = normalize_path(&raw)? {
            if uncompressed > 30_000_000_000 || compressed > 30_000_000_000 { return Err(format!("An archive entry exceeds the supported size: {path}")); }
            let key = path.to_lowercase();
            if !seen.insert(key) { return Err(format!("Archive contains duplicate virtual path: {path}")); }
            total = total.checked_add(uncompressed).ok_or("Archive uncompressed size exceeds safe indexing limits")?;
            let data_start = local_offset.checked_add(30).ok_or("ZIP local offset overflow")?;
            let data_end = data_start.checked_add(compressed).ok_or("ZIP entry data offset overflow")?;
            if data_end > central_offset { return Err(format!("ZIP entry data overlaps central directory: {path}")); }
            entries.push(Entry { path, uncompressed_size: uncompressed, compressed_size: compressed,
                compression_method: method, flags, crc32: crc, local_offset });
        }
        cursor = end;
        if i % 128 == 0 { /* bounded parser loop; caller runs this in a worker */ }
    }
    if cursor != central.len() { return Err("Unexpected trailing bytes in ZIP central directory".into()); }
    entries.sort_by(|a,b| a.path.to_lowercase().cmp(&b.path.to_lowercase()).then(a.path.cmp(&b.path)));
    Ok(ParsedIndex { entry_count: entries.len(), total_uncompressed_bytes: total, entries })
}

/// Parse validated ZIP central-directory records. Inputs are small bounded slices,
/// never the complete route archive. Local headers are independently validated by
/// the browser storage layer before descriptors are persisted.
#[wasm_bindgen]
pub fn parse_central_directory(central: &[u8], archive_size: u64, central_offset: u64, entry_count: u32) -> Result<JsValue, JsValue> {
    let parsed = parse(central, archive_size, central_offset, entry_count as u64).map_err(|e| JsValue::from_str(&e))?;
    serde_wasm_bindgen::to_value(&parsed).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal_paths() {
        assert!(normalize_path("../evil").is_err());
        assert!(normalize_path("C:/evil").is_err());
        assert_eq!(normalize_path("folder/file.trk").unwrap().unwrap(), "folder/file.trk");
    }
    #[test]
    fn rejects_unsupported_compression() {
        let mut central = vec![0u8; 47];
        central[0..4].copy_from_slice(&CENTRAL.to_le_bytes());
        central[8..10].copy_from_slice(&0u16.to_le_bytes());
        central[10..12].copy_from_slice(&99u16.to_le_bytes());
        central[28..30].copy_from_slice(&1u16.to_le_bytes());
        central[46] = b'x';
        let mut tail = vec![0u8;22];
        tail[0..4].copy_from_slice(&EOCD.to_le_bytes());
        tail[8..10].copy_from_slice(&1u16.to_le_bytes());
        tail[10..12].copy_from_slice(&1u16.to_le_bytes());
        tail[12..16].copy_from_slice(&(47u32).to_le_bytes());
        tail[16..20].copy_from_slice(&(0u32).to_le_bytes());
        assert!(parse(&central, 69, 0, 1).unwrap_err().contains("Unsupported ZIP compression"));
    }
}
