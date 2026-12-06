use encoding_rs::WINDOWS_1252;
use serde::Serialize;
use wasm_bindgen::prelude::*;

const EOCD: u32 = 0x06054b50;
const ZIP64_EOCD: u32 = 0x06064b50;
const ZIP64_LOCATOR: u32 = 0x07064b50;
const CENTRAL: u32 = 0x02014b50;
const MAX_ENTRIES: usize = 100_000;
const MAX_DIRECTORY_BYTES: usize = 256 * 1024 * 1024;
const U16_MAX: u16 = u16::MAX;
const U32_MAX: u32 = u32::MAX;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Entry {
    path: String,
    uncompressed_size: u64,
    compressed_size: u64,
    compression_method: u16,
    crc32: u32,
    local_offset: u64,
}

#[derive(Serialize)]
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
fn u64_at(b: &[u8], p: usize) -> Result<u64, String> {
    let s = b.get(p..p + 8).ok_or("Truncated ZIP64 field")?;
    Ok(u64::from_le_bytes(s.try_into().unwrap()))
}
fn find_eocd(tail: &[u8]) -> Result<usize, String> {
    if tail.len() < 22 { return Err("ZIP end-of-central-directory record was not found".into()); }
    for p in (0..=tail.len() - 22).rev() {
        if u32_at(tail, p)? == EOCD {
            let comment = u16_at(tail, p + 20)? as usize;
            if p + 22 + comment == tail.len() { return Ok(p); }
        }
    }
    Err("ZIP end-of-central-directory record was not found".into())
}
fn zip64_value(extra: &[u8], mut pos: usize, end: usize, width: usize) -> Result<u64, String> {
    if pos + width > end { return Err("Incomplete ZIP64 extended information".into()); }
    if width == 4 { Ok(u32_at(extra, pos)? as u64) } else { u64_at(extra, pos) }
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
    if replaced.ends_with('/') { return Ok(None); }
    if replaced.is_empty() || replaced.starts_with('/') || replaced.starts_with("//")
        || replaced.as_bytes().get(1) == Some(&b':') || replaced.contains('\0') {
        return Err("Archive contains a rooted or invalid entry path".into());
    }
    let parts: Vec<&str> = replaced.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|p| *p == "." || *p == ".." || p.contains(':')) {
        return Err("Archive contains an unsafe path traversal entry".into());
    }
    Ok(Some(parts.join("/")))
}

fn parse(tail: &[u8], central: &[u8], archive_size: u64) -> Result<ParsedIndex, String> {
    if tail.len() > 65_557 { return Err("ZIP tail exceeds EOCD scan limit".into()); }
    if central.len() > MAX_DIRECTORY_BYTES { return Err("ZIP central directory exceeds 256 MiB".into()); }
    let eocd = find_eocd(tail)?;
    let disk = u16_at(tail, eocd + 4)?;
    let central_disk = u16_at(tail, eocd + 6)?;
    let mut count = u16_at(tail, eocd + 10)? as u64;
    let mut central_size = u32_at(tail, eocd + 12)? as u64;
    let mut central_offset = u32_at(tail, eocd + 16)? as u64;
    if disk != 0 || central_disk != 0 || u16_at(tail, eocd + 8)? != u16_at(tail, eocd + 10)? {
        return Err("Multi-disk ZIP archives are not supported".into());
    }
    if count == U16_MAX as u64 || central_size == U32_MAX as u64 || central_offset == U32_MAX as u64 {
        let tail_start = archive_size.saturating_sub(tail.len() as u64);
        let loc_abs = tail_start + eocd as u64 - 20;
        if loc_abs + 20 > archive_size { return Err("ZIP64 locator is missing".into()); }
        // ZIP64 locator/header are read by the caller and passed as the first 56 bytes
        // of the tail-independent metadata trailer in the expanded tail format.
        return Err("ZIP64 archives require the extended metadata parser".into());
    }
    if count as usize > MAX_ENTRIES { return Err("Archive contains more than 100000 entries".into()); }
    if central_size as usize != central.len() { return Err("ZIP central-directory length does not match EOCD".into()); }
    if central_offset.checked_add(central_size).filter(|v| *v <= archive_size).is_none() {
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
        let mut disk_start = u16_at(central, cursor + 34)?;
        let mut local_offset = u32_at(central, cursor + 42)? as u64;
        let end = cursor.checked_add(46 + name_len + extra_len + comment_len).ok_or("ZIP entry length overflow")?;
        if end > central.len() { return Err("Truncated ZIP central-directory entry".into()); }
        if flags & 1 != 0 { return Err("Encrypted ZIP entries are not supported".into()); }
        if method != 0 && method != 8 { return Err(format!("Unsupported ZIP compression method {method}")); }
        let raw = decode_name(&central[cursor + 46..cursor + 46 + name_len], flags & 0x800 != 0)?;
        let extra_start = cursor + 46 + name_len;
        let extra = &central[extra_start..extra_start + extra_len];
        let (zu, zc, zo, zd) = zip64_fields(extra, uncompressed == U32_MAX as u64,
            compressed == U32_MAX as u64, local_offset == U32_MAX as u64, disk_start == U16_MAX)?;
        if let Some(v)=zu { uncompressed=v; } if let Some(v)=zc { compressed=v; }
        if let Some(v)=zo { local_offset=v; } if let Some(v)=zd { disk_start=v as u16; }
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
                compression_method: method, crc32: crc, local_offset });
        }
        cursor = end;
        if i % 128 == 0 { /* bounded parser loop; caller runs this in a worker */ }
    }
    if cursor != central.len() { return Err("Unexpected trailing bytes in ZIP central directory".into()); }
    entries.sort_by(|a,b| a.path.to_lowercase().cmp(&b.path.to_lowercase()).then(a.path.cmp(&b.path)));
    Ok(ParsedIndex { entry_count: entries.len(), total_uncompressed_bytes: total, entries })
}

/// Parse ZIP EOCD and central-directory records. Inputs are small bounded slices,
/// never the complete route archive. Local headers are independently validated by
/// the browser storage layer before descriptors are persisted.
#[wasm_bindgen]
pub fn parse_central_directory(tail: &[u8], central: &[u8], archive_size: u64) -> Result<JsValue, JsValue> {
    let parsed = parse(tail, central, archive_size).map_err(|e| JsValue::from_str(&e))?;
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
        assert!(parse(&tail, &central, 69).unwrap_err().contains("Unsupported ZIP compression"));
    }
}
