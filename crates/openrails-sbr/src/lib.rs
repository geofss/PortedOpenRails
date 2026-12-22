// SPDX-License-Identifier: GPL-3.0-or-later
//! Structured binary reader for uncompressed MSTS/Open Rails SBR files.
//! The block layout and SIMISA header handling follow Open Rails SBR.cs.

#![forbid(unsafe_code)]

use flate2::read::DeflateDecoder;
use std::error::Error;
use std::fmt;
use std::io::Read;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SbrError {
    pub file_name: String,
    pub byte_offset: usize,
    pub message: String,
}

impl SbrError {
    fn new(file_name: &str, byte_offset: usize, message: impl Into<String>) -> Self {
        Self {
            file_name: file_name.to_owned(),
            byte_offset,
            message: message.into(),
        }
    }
}

impl fmt::Display for SbrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:byte {}: {}",
            self.file_name, self.byte_offset, self.message
        )
    }
}

impl Error for SbrError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SbrContentKind {
    Text,
    Binary,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SbrHeader {
    pub signature: String,
    pub subheader: String,
    pub unicode: bool,
    pub compressed: bool,
    pub content_kind: SbrContentKind,
    pub token_offset: u32,
    pub payload_offset: usize,
}

impl SbrHeader {
    /// Parse the fixed SIMISA and subheader fields. Use SbrFile::open for
    /// compressed files so the DEFLATE stream can be expanded first.
    pub fn parse(bytes: &[u8], file_name: &str) -> Result<Self, SbrError> {
        if bytes.starts_with(&[0xFF, 0xFE]) {
            if bytes.len() < 66 {
                return Err(SbrError::new(
                    file_name,
                    bytes.len(),
                    "truncated UTF-16 SIMISA header",
                ));
            }
            let signature = decode_utf16(&bytes[2..34])
                .map_err(|message| SbrError::new(file_name, 2, message))?;
            let subheader = decode_utf16(&bytes[34..66])
                .map_err(|message| SbrError::new(file_name, 34, message))?;
            Self::from_fields(signature, subheader, true, 66, file_name)
        } else {
            if bytes.len() < 32 {
                return Err(SbrError::new(
                    file_name,
                    bytes.len(),
                    "truncated ASCII SIMISA header",
                ));
            }
            let signature = String::from_utf8_lossy(&bytes[..8]).into_owned();
            if signature.starts_with("SIMISA@F") {
                return Err(SbrError::new(
                    file_name,
                    16,
                    "compressed SIMISA@F content requires the DEFLATE adapter",
                ));
            }
            let subheader_offset = if signature.starts_with("\r\nSIMISA") {
                20
            } else {
                16
            };
            let payload_offset = subheader_offset + 16;
            if bytes.len() < payload_offset {
                return Err(SbrError::new(
                    file_name,
                    bytes.len(),
                    "truncated SIMISA subheader",
                ));
            }
            let subheader = String::from_utf8_lossy(&bytes[subheader_offset..subheader_offset + 8])
                .into_owned();
            Self::from_fields(signature, subheader, false, payload_offset, file_name)
        }
    }

    fn from_fields(
        signature: String,
        subheader: String,
        unicode: bool,
        payload_offset: usize,
        file_name: &str,
    ) -> Result<Self, SbrError> {
        if !signature.starts_with("SIMISA@@") && !signature.starts_with("\r\nSIMISA") {
            return Err(SbrError::new(
                file_name,
                0,
                format!("unrecognized SIMISA header '{signature}'"),
            ));
        }
        let kind = match subheader.chars().nth(7) {
            Some('t') => SbrContentKind::Text,
            Some('b') => SbrContentKind::Binary,
            other => {
                return Err(SbrError::new(
                    file_name,
                    payload_offset.saturating_sub(16),
                    format!("unrecognized SIMISA subheader '{subheader}' ({other:?})"),
                ));
            }
        };
        let token_offset = if subheader.chars().nth(5) == Some('w') {
            300
        } else {
            0
        };
        Ok(Self {
            signature,
            subheader,
            unicode,
            compressed: false,
            content_kind: kind,
            token_offset,
            payload_offset,
        })
    }
}

fn decompress_simisa_if_needed(
    bytes: Arc<[u8]>,
    file_name: &str,
) -> Result<(Arc<[u8]>, Option<String>), SbrError> {
    let unicode = bytes.starts_with(&[0xFF, 0xFE]);
    let (signature, header_size, compressed_start) = if unicode {
        if bytes.len() < 34 {
            return Err(SbrError::new(
                file_name,
                bytes.len(),
                "truncated UTF-16 SIMISA header",
            ));
        }
        (
            decode_utf16(&bytes[2..34]).map_err(|message| SbrError::new(file_name, 2, message))?,
            34,
            36,
        )
    } else {
        if bytes.len() < 16 {
            return Err(SbrError::new(
                file_name,
                bytes.len(),
                "truncated ASCII SIMISA header",
            ));
        }
        (String::from_utf8_lossy(&bytes[..8]).into_owned(), 16, 18)
    };

    if !signature.starts_with("SIMISA@F") {
        return Ok((bytes, None));
    }
    if bytes.len() < compressed_start {
        return Err(SbrError::new(
            file_name,
            bytes.len(),
            "truncated compressed SIMISA header",
        ));
    }

    let mut decoder = DeflateDecoder::new(&bytes[compressed_start..]);
    let mut decoded = Vec::new();
    decoder.read_to_end(&mut decoded).map_err(|error| {
        SbrError::new(
            file_name,
            compressed_start,
            format!("DEFLATE decode failed: {error}"),
        )
    })?;

    let mut reconstructed = bytes[..header_size].to_vec();
    if unicode {
        let compression_marker = 2 + 7 * 2;
        reconstructed[compression_marker] = b'@';
        reconstructed[compression_marker + 1] = 0;
    } else {
        reconstructed[7] = b'@';
    }
    reconstructed.extend_from_slice(&decoded);
    Ok((Arc::from(reconstructed), Some(signature)))
}

#[derive(Clone, Debug)]
pub struct SbrTextPayload {
    data: Arc<[u8]>,
    start: usize,
}

impl SbrTextPayload {
    pub fn as_bytes(&self) -> &[u8] {
        &self.data[self.start..]
    }
}

#[derive(Clone, Debug)]
pub enum SbrPayload {
    Text(SbrTextPayload),
    Binary(BinaryBlockReader),
}

#[derive(Clone, Debug)]
pub struct SbrFile {
    pub header: SbrHeader,
    pub payload: SbrPayload,
}

impl SbrFile {
    pub fn open(bytes: impl Into<Vec<u8>>, file_name: impl Into<String>) -> Result<Self, SbrError> {
        Self::open_shared(Arc::from(bytes.into()), file_name)
    }

    /// Open an existing shared route-file buffer without copying the package
    /// bytes. The payload reader retains the same allocation and a bounded range.
    pub fn open_shared(bytes: Arc<[u8]>, file_name: impl Into<String>) -> Result<Self, SbrError> {
        let file_name = file_name.into();
        let (bytes, compressed_signature) = decompress_simisa_if_needed(bytes, &file_name)?;
        let mut header = SbrHeader::parse(&bytes, &file_name)?;
        if let Some(signature) = compressed_signature {
            header.signature = signature;
            header.compressed = true;
        }
        let content = match header.content_kind {
            SbrContentKind::Text => SbrPayload::Text(SbrTextPayload {
                data: Arc::clone(&bytes),
                start: header.payload_offset,
            }),
            SbrContentKind::Binary => SbrPayload::Binary(BinaryBlockReader::root(
                bytes,
                header.payload_offset,
                file_name,
                header.token_offset,
            )),
        };
        Ok(Self {
            header,
            payload: content,
        })
    }
}

#[derive(Clone, Debug)]
pub struct BinaryBlockReader {
    data: Arc<[u8]>,
    cursor: usize,
    end: usize,
    file_name: String,
    token_offset: u32,
    id: Option<u32>,
    flags: u16,
    label: Option<String>,
}

impl BinaryBlockReader {
    fn root(data: Arc<[u8]>, cursor: usize, file_name: String, token_offset: u32) -> Self {
        let end = data.len();
        Self {
            data,
            cursor,
            end,
            file_name,
            token_offset,
            id: None,
            flags: 0,
            label: None,
        }
    }

    fn child(&self, cursor: usize, end: usize, id: u32, flags: u16, label: String) -> Self {
        Self {
            data: Arc::clone(&self.data),
            cursor,
            end,
            file_name: self.file_name.clone(),
            token_offset: self.token_offset,
            id: Some(id),
            flags,
            label: Some(label),
        }
    }

    pub fn id(&self) -> Option<u32> {
        self.id
    }

    pub fn flags(&self) -> u16 {
        self.flags
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn position(&self) -> usize {
        self.cursor
    }

    pub fn remaining_bytes(&self) -> usize {
        self.end.saturating_sub(self.cursor)
    }

    pub fn end_of_block(&self) -> bool {
        self.cursor >= self.end
    }

    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], SbrError> {
        let start = self.cursor;
        let end = start
            .checked_add(N)
            .ok_or_else(|| SbrError::new(&self.file_name, start, "byte offset overflow"))?;
        if end > self.end {
            return Err(SbrError::new(
                &self.file_name,
                start,
                format!("unexpected end of block; needed {N} bytes"),
            ));
        }
        let mut output = [0; N];
        output.copy_from_slice(&self.data[start..end]);
        self.cursor = end;
        Ok(output)
    }

    fn read_bytes(&mut self, count: usize) -> Result<&[u8], SbrError> {
        let start = self.cursor;
        let end = start
            .checked_add(count)
            .ok_or_else(|| SbrError::new(&self.file_name, start, "byte offset overflow"))?;
        if end > self.end {
            return Err(SbrError::new(
                &self.file_name,
                start,
                format!("unexpected end of block; needed {count} bytes"),
            ));
        }
        self.cursor = end;
        Ok(&self.data[start..end])
    }

    pub fn read_flags(&mut self) -> Result<u32, SbrError> {
        self.read_u32()
    }

    pub fn read_u16(&mut self) -> Result<u16, SbrError> {
        Ok(u16::from_le_bytes(self.read_exact()?))
    }

    pub fn read_u32(&mut self) -> Result<u32, SbrError> {
        Ok(u32::from_le_bytes(self.read_exact()?))
    }

    pub fn read_i32(&mut self) -> Result<i32, SbrError> {
        Ok(i32::from_le_bytes(self.read_exact()?))
    }

    pub fn read_f32(&mut self) -> Result<f32, SbrError> {
        Ok(f32::from_le_bytes(self.read_exact()?))
    }

    pub fn read_string(&mut self) -> Result<String, SbrError> {
        let count = usize::from(self.read_u16()?);
        let byte_count = count
            .checked_mul(2)
            .ok_or_else(|| SbrError::new(&self.file_name, self.cursor, "string length overflow"))?;
        let bytes = self.read_bytes(byte_count)?;
        decode_utf16(bytes)
            .map_err(|message| SbrError::new(&self.file_name, self.cursor - byte_count, message))
    }

    pub fn read_vector3(&mut self) -> Result<[f32; 3], SbrError> {
        Ok([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }

    /// Read a child block and advance this reader to the end of that child's
    /// record, matching the native reader's parent RemainingBytes accounting.
    pub fn read_sub_block(&mut self) -> Result<Self, SbrError> {
        let block_start = self.cursor;
        let raw_id = u32::from(self.read_u16()?);
        let id = raw_id
            .checked_add(self.token_offset)
            .ok_or_else(|| SbrError::new(&self.file_name, block_start, "token ID overflow"))?;
        let flags = self.read_u16()?;
        let record_length = usize::try_from(self.read_u32()?)
            .map_err(|_| SbrError::new(&self.file_name, block_start, "record length overflow"))?;
        let record_start = self.cursor;
        let record_end = record_start
            .checked_add(record_length)
            .ok_or_else(|| SbrError::new(&self.file_name, block_start, "record end overflow"))?;
        if record_end > self.end {
            return Err(SbrError::new(
                &self.file_name,
                block_start,
                format!(
                    "block record ends at {record_end}, beyond parent boundary {}",
                    self.end
                ),
            ));
        }
        if record_length == 0 {
            return Err(SbrError::new(
                &self.file_name,
                record_start,
                "block record is missing its label-length byte",
            ));
        }

        let label_length = usize::from(self.read_exact::<1>()?[0]);
        let label_byte_length = label_length
            .checked_mul(2)
            .ok_or_else(|| SbrError::new(&self.file_name, record_start, "label length overflow"))?;
        if self.cursor + label_byte_length > record_end {
            return Err(SbrError::new(
                &self.file_name,
                self.cursor,
                "block label extends beyond its record boundary",
            ));
        }
        let label_bytes = self.read_bytes(label_byte_length)?;
        let label = decode_utf16(label_bytes).map_err(|message| {
            SbrError::new(&self.file_name, self.cursor - label_byte_length, message)
        })?;
        let child_cursor = self.cursor;
        self.cursor = record_end;
        Ok(self.child(child_cursor, record_end, id, flags, label))
    }

    /// Consume any unparsed remainder and return the number of bytes skipped.
    /// Native SBR reports trailing bytes as a warning and advances to the end.
    pub fn verify_end_of_block(&mut self) -> usize {
        let remaining = self.remaining_bytes();
        self.cursor = self.end;
        remaining
    }

    pub fn skip(&mut self) {
        self.cursor = self.end;
    }
}

fn decode_utf16(bytes: &[u8]) -> Result<String, String> {
    if !bytes.len().is_multiple_of(2) {
        return Err("UTF-16 byte count is not even".to_owned());
    }
    let (pairs, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("UTF-16 byte count is not even".to_owned());
    }
    let units = pairs
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect::<Vec<_>>();
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii_header(subheader: &str) -> Vec<u8> {
        let mut bytes = b"SIMISA@@@@@@@@@@".to_vec();
        let mut sub = [0_u8; 16];
        sub[..8].copy_from_slice(subheader.as_bytes());
        bytes.extend_from_slice(&sub);
        bytes
    }

    fn utf16_field(value: &str) -> Vec<u8> {
        let mut units: Vec<u16> = value.encode_utf16().collect();
        units.resize(16, u16::from(b'@'));
        units
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    fn binary_block(id: u16, flags: u16, label: &str, payload: &[u8]) -> Vec<u8> {
        let label: Vec<u16> = label.encode_utf16().collect();
        let mut label_bytes = Vec::new();
        for unit in &label {
            label_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let record_length = 1 + label_bytes.len() + payload.len();
        let mut block = Vec::new();
        block.extend_from_slice(&id.to_le_bytes());
        block.extend_from_slice(&flags.to_le_bytes());
        block.extend_from_slice(&(record_length as u32).to_le_bytes());
        block.push(label.len() as u8);
        block.extend_from_slice(&label_bytes);
        block.extend_from_slice(payload);
        block
    }

    #[test]
    fn parses_ascii_binary_header_and_payload_offset() {
        let bytes = ascii_header("JINX0b1b");
        let header = SbrHeader::parse(&bytes, "route.tdb").unwrap();
        assert_eq!(header.signature, "SIMISA@@");
        assert_eq!(header.subheader, "JINX0b1b");
        assert_eq!(header.content_kind, SbrContentKind::Binary);
        assert_eq!(header.payload_offset, 32);
        assert_eq!(header.token_offset, 0);
    }

    #[test]
    fn applies_world_file_token_offset() {
        let bytes = ascii_header("JINX0w1b");
        let header = SbrHeader::parse(&bytes, "tile.w").unwrap();
        assert_eq!(header.token_offset, 300);
    }

    #[test]
    fn reads_binary_block_header_label_and_typed_data() {
        let mut bytes = ascii_header("JINX0b1b");
        bytes.extend(binary_block(0x1234, 0xABCD, "A", &42_i32.to_le_bytes()));
        let file = SbrFile::open(bytes, "route.tdb").unwrap();
        let SbrPayload::Binary(mut root) = file.payload else {
            panic!("expected binary payload");
        };
        let mut block = root.read_sub_block().unwrap();
        assert_eq!(block.id(), Some(0x1234));
        assert_eq!(block.flags(), 0xABCD);
        assert_eq!(block.label(), Some("A"));
        assert_eq!(block.read_i32().unwrap(), 42);
        assert_eq!(block.verify_end_of_block(), 0);
        assert!(root.end_of_block());
    }

    #[test]
    fn reads_nested_blocks_with_independent_bounded_cursors() {
        let inner = binary_block(7, 0, "", &99_u32.to_le_bytes());
        let outer = binary_block(8, 1, "outer", &inner);
        let mut bytes = ascii_header("JINX0b1b");
        bytes.extend(outer);
        let file = SbrFile::open(bytes, "nested.tdb").unwrap();
        let SbrPayload::Binary(mut root) = file.payload else {
            panic!("expected binary payload");
        };
        let mut outer = root.read_sub_block().unwrap();
        let mut inner = outer.read_sub_block().unwrap();
        assert_eq!(inner.id(), Some(7));
        assert_eq!(inner.read_u32().unwrap(), 99);
        assert_eq!(inner.verify_end_of_block(), 0);
        assert_eq!(outer.verify_end_of_block(), 0);
    }

    #[test]
    fn rejects_records_that_extend_beyond_the_parent() {
        let mut bytes = ascii_header("JINX0b1b");
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&100_u32.to_le_bytes());
        bytes.push(0);
        let file = SbrFile::open(bytes, "truncated.tdb").unwrap();
        let SbrPayload::Binary(mut root) = file.payload else {
            panic!("expected binary payload");
        };
        assert!(
            root.read_sub_block()
                .unwrap_err()
                .message
                .contains("beyond parent boundary")
        );
    }

    #[test]
    fn opens_shared_route_file_storage_without_copying() {
        let mut bytes = ascii_header("JINX0t1t");
        bytes.extend_from_slice(b"Shared payload");
        let shared: Arc<[u8]> = Arc::from(bytes);
        let file = SbrFile::open_shared(Arc::clone(&shared), "shared.trk").unwrap();
        let SbrPayload::Text(text) = file.payload else {
            panic!("expected text payload");
        };
        assert!(Arc::ptr_eq(&shared, &text.data));
        assert_eq!(text.as_bytes(), b"Shared payload");
    }

    #[test]
    fn decompresses_compressed_binary_sbr_files() {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;

        let block = binary_block(0x2345, 0x0102, "compressed", &123_i32.to_le_bytes());
        let mut decompressed = [b"JINX0b1b".as_slice(), &[0_u8; 8]].concat();
        decompressed.extend(block);

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&decompressed).unwrap();
        let compressed = encoder.finish().unwrap();

        let mut bytes = b"SIMISA@F@@@@@@@@".to_vec();
        bytes.extend_from_slice(&[0x78, 0x9C]);
        bytes.extend(compressed);

        let file = SbrFile::open(bytes, "compressed.tdb").unwrap();
        assert!(file.header.compressed);
        assert_eq!(file.header.signature, "SIMISA@F");
        let SbrPayload::Binary(mut root) = file.payload else {
            panic!("expected binary payload");
        };
        let mut block = root.read_sub_block().unwrap();
        assert_eq!(block.id(), Some(0x2345));
        assert_eq!(block.label(), Some("compressed"));
        assert_eq!(block.read_i32().unwrap(), 123);
    }


    #[test]
    fn decompresses_utf16_compressed_sbr_files() {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut decompressed = utf16_field("JINX0b1b");
        decompressed.extend(binary_block(0x3456, 0x0001, "wide", &456_i32.to_le_bytes()));

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&decompressed).unwrap();
        let compressed = encoder.finish().unwrap();

        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(utf16_field("SIMISA@F"));
        bytes.extend_from_slice(&[0x78, 0x9C]);
        bytes.extend(compressed);

        let file = SbrFile::open(bytes, "unicode-compressed.tdb").unwrap();
        assert!(file.header.unicode);
        assert!(file.header.compressed);
        assert!(file.header.signature.starts_with("SIMISA@F"));
        let SbrPayload::Binary(mut root) = file.payload else {
            panic!("expected binary payload");
        };
        let mut block = root.read_sub_block().unwrap();
        assert_eq!(block.id(), Some(0x3456));
        assert_eq!(block.label(), Some("wide"));
        assert_eq!(block.read_i32().unwrap(), 456);
    }

    #[test]
    fn rejects_truncated_compressed_streams() {
        let mut bytes = b"SIMISA@F@@@@@@@@".to_vec();
        bytes.extend_from_slice(&[0x78, 0x9C, 0x00, 0x01]);
        let error = SbrFile::open(bytes, "broken.tdb").unwrap_err();
        assert!(error.message.contains("DEFLATE decode failed"));
    }

    #[test]
    fn parses_text_content_kind_without_treating_it_as_binary() {
        let mut bytes = ascii_header("JINX0t1t");
        bytes.extend_from_slice(b"Route ( Demo )");
        let file = SbrFile::open(bytes, "route.trk").unwrap();
        assert_eq!(file.header.content_kind, SbrContentKind::Text);
        let SbrPayload::Text(text) = file.payload else {
            panic!("expected text payload");
        };
        assert_eq!(text.as_bytes(), b"Route ( Demo )");
    }
}
