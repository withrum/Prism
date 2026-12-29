//! Zero-dependency protobuf wire-format scanner for Xray `geosite.dat` (`GeoSiteList`) and
//! `geoip.dat` (`GeoIPList`) archives.
//!
//! Xray's `memconservative` loader scans a `.dat` file sequentially for a target `country_code`
//! and fails with `failed to check code <CODE> from <file>.dat > EOF` (exit status 23) whenever
//! either the requested code is absent from the file or the file itself is truncated/corrupted.
//! Extracting the set of valid uppercased codes up front lets `config_gen::xray` validate,
//! remap, or gracefully omit unavailable tags before Xray ever starts.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Upper bound on `.dat` file size accepted by the scanner (128 MiB).
const MAX_GEODATA_FILE_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum byte length of a single `country_code` string field.
const MAX_COUNTRY_CODE_BYTES: u64 = 512;

/// Parsed inventory of Xray `.dat` geodata assets found in `asset_dir`.
#[derive(Debug, Clone, Default)]
pub struct XrayGeoAssets {
    /// Directory passed to Xray via `XRAY_LOCATION_ASSET` (also consulted for `ext:<file>:<code>`).
    pub asset_dir: Option<PathBuf>,
    /// Uppercased `country_code` entries present in `geoip.dat` (`None` if missing or invalid).
    pub geoip_codes: Option<HashSet<String>>,
    /// Uppercased `country_code` entries present in `geosite.dat` (`None` if missing or invalid).
    pub geosite_codes: Option<HashSet<String>>,
    /// Validation error when `geoip.dat` exists on disk but failed protobuf validation.
    pub geoip_error: Option<String>,
    /// Validation error when `geosite.dat` exists on disk but failed protobuf validation.
    pub geosite_error: Option<String>,
}

impl XrayGeoAssets {
    /// Empty asset inventory (neither `geoip.dat` nor `geosite.dat` available).
    pub fn none() -> Self {
        Self::default()
    }

    /// Inspect `geoip.dat` and `geosite.dat` inside `asset_dir`.
    pub fn from_asset_dir(asset_dir: Option<&Path>) -> Self {
        let Some(dir) = asset_dir else {
            return Self::none();
        };
        let mut out = Self {
            asset_dir: Some(dir.to_path_buf()),
            ..Self::default()
        };

        let geoip_path = dir.join("geoip.dat");
        if geoip_path.is_file() {
            match parse_geodata_codes_file(&geoip_path) {
                Ok(codes) => out.geoip_codes = Some(codes),
                Err(err) => out.geoip_error = Some(err),
            }
        }

        let geosite_path = dir.join("geosite.dat");
        if geosite_path.is_file() {
            match parse_geodata_codes_file(&geosite_path) {
                Ok(codes) => out.geosite_codes = Some(codes),
                Err(err) => out.geosite_error = Some(err),
            }
        }

        out
    }

    #[cfg(test)]
    pub fn from_code_sets(
        geoip_codes: Option<HashSet<String>>,
        geosite_codes: Option<HashSet<String>>,
    ) -> Self {
        Self {
            asset_dir: None,
            geoip_codes: geoip_codes
                .map(|s| s.into_iter().map(|c| c.trim().to_ascii_uppercase()).collect()),
            geosite_codes: geosite_codes
                .map(|s| s.into_iter().map(|c| c.trim().to_ascii_uppercase()).collect()),
            geoip_error: None,
            geosite_error: None,
        }
    }

    pub fn has_geoip(&self) -> bool {
        self.geoip_codes.is_some()
    }

    pub fn has_geosite(&self) -> bool {
        self.geosite_codes.is_some()
    }

    pub fn has_geoip_code(&self, code: &str) -> bool {
        let upper = code.trim().to_ascii_uppercase();
        self.geoip_codes
            .as_ref()
            .map(|s| s.contains(&upper))
            .unwrap_or(false)
    }

    pub fn has_geosite_code(&self, code: &str) -> bool {
        let upper = code.trim().to_ascii_uppercase();
        self.geosite_codes
            .as_ref()
            .map(|s| s.contains(&upper))
            .unwrap_or(false)
    }
}

/// Validate a single-segment `.dat` filename for `ext:<file>:<code>` references.
pub fn is_safe_dat_filename(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !name.chars().any(|c| c.is_control())
}

/// Parse and structurally validate all `country_code` entries from an in-memory `.dat` payload.
pub fn parse_geodata_codes_bytes(bytes: &[u8]) -> Result<HashSet<String>, String> {
    let total_len = bytes.len() as u64;
    let mut cursor = Cursor::new(bytes);
    parse_geodata_codes_reader(&mut cursor, total_len)
}

/// Parse and structurally validate all `country_code` entries from a `.dat` file on disk.
///
/// Uses seeking over domain/CIDR payloads so a ~7.5 MiB `geosite.dat` is scanned in a few
/// milliseconds without allocating the full file in memory, while still verifying top-level
/// protobuf framing all the way to EOF.
pub fn parse_geodata_codes_file(path: &Path) -> Result<HashSet<String>, String> {
    let file = File::open(path).map_err(|e| format!("open {}: {}", path.display(), e))?;
    let total_len = file
        .metadata()
        .map_err(|e| format!("stat {}: {}", path.display(), e))?
        .len();
    let mut reader = BufReader::new(file);
    parse_geodata_codes_reader(&mut reader, total_len)
}

fn read_varint<R: Read>(reader: &mut R, pos: &mut u64, limit: u64) -> Result<u64, String> {
    let mut value: u64 = 0;
    let mut shift: u32 = 0;
    let mut byte = [0u8; 1];

    for i in 0..10 {
        if *pos >= limit {
            return Err("unexpected EOF while reading protobuf varint".into());
        }
        reader
            .read_exact(&mut byte)
            .map_err(|e| format!("read protobuf varint: {}", e))?;
        *pos += 1;
        let b = byte[0];
        if i == 9 && b > 1 {
            return Err("protobuf varint overflow".into());
        }
        value |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(value);
        }
        shift += 7;
    }

    Err("unterminated protobuf varint".into())
}

fn skip_bytes<R: Read + Seek>(
    reader: &mut R,
    pos: &mut u64,
    len: u64,
    limit: u64,
) -> Result<(), String> {
    if len > limit.saturating_sub(*pos) {
        return Err("truncated geodata entry (unexpected EOF)".into());
    }
    if len > 0 {
        let delta = i64::try_from(len).map_err(|_| "geodata entry length overflow".to_string())?;
        reader
            .seek(SeekFrom::Current(delta))
            .map_err(|e| format!("seek geodata: {}", e))?;
        *pos += len;
    }
    Ok(())
}

fn parse_geodata_codes_reader<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
) -> Result<HashSet<String>, String> {
    if total_len == 0 {
        return Err("empty geodata file".into());
    }
    if total_len > MAX_GEODATA_FILE_BYTES {
        return Err(format!(
            "geodata file exceeds {} MiB limit",
            MAX_GEODATA_FILE_BYTES / (1024 * 1024)
        ));
    }

    let mut codes = HashSet::new();
    let mut pos: u64 = 0;

    while pos < total_len {
        let tag = read_varint(reader, &mut pos, total_len)?;
        let field_num = tag >> 3;
        let wire_type = (tag & 7) as u8;
        if field_num == 0 {
            return Err("invalid protobuf field number 0".into());
        }

        match wire_type {
            0 => {
                let _ = read_varint(reader, &mut pos, total_len)?;
            }
            1 => skip_bytes(reader, &mut pos, 8, total_len)?,
            5 => skip_bytes(reader, &mut pos, 4, total_len)?,
            2 => {
                let len = read_varint(reader, &mut pos, total_len)?;
                if len > total_len.saturating_sub(pos) {
                    return Err("truncated geodata entry (unexpected EOF)".into());
                }
                let entry_end = pos + len;
                if field_num == 1 {
                    while pos < entry_end {
                        let etag = read_varint(reader, &mut pos, entry_end)?;
                        let efn = etag >> 3;
                        let ewt = (etag & 7) as u8;
                        if efn == 0 {
                            return Err("invalid protobuf field number 0 inside entry".into());
                        }
                        match ewt {
                            0 => {
                                let _ = read_varint(reader, &mut pos, entry_end)?;
                            }
                            1 => skip_bytes(reader, &mut pos, 8, entry_end)?,
                            5 => skip_bytes(reader, &mut pos, 4, entry_end)?,
                            2 => {
                                let elen = read_varint(reader, &mut pos, entry_end)?;
                                if elen > entry_end.saturating_sub(pos) {
                                    return Err("truncated geodata field (unexpected EOF)".into());
                                }
                                if efn == 1 {
                                    if elen == 0 || elen > MAX_COUNTRY_CODE_BYTES {
                                        return Err("invalid geodata country_code length".into());
                                    }
                                    let mut buf = vec![0u8; elen as usize];
                                    reader
                                        .read_exact(&mut buf)
                                        .map_err(|e| format!("read country_code: {}", e))?;
                                    pos += elen;
                                    let raw = std::str::from_utf8(&buf)
                                        .map_err(|_| "non-UTF8 country_code in geodata".to_string())?;
                                    let trimmed = raw.trim();
                                    if trimmed.is_empty()
                                        || trimmed.chars().any(|c| c.is_control())
                                    {
                                        return Err(
                                            "invalid country_code characters in geodata".into(),
                                        );
                                    }
                                    codes.insert(trimmed.to_ascii_uppercase());
                                    let rem = entry_end.saturating_sub(pos);
                                    skip_bytes(reader, &mut pos, rem, entry_end)?;
                                    break;
                                } else {
                                    skip_bytes(reader, &mut pos, elen, entry_end)?;
                                }
                            }
                            _ => {
                                return Err(format!(
                                    "invalid protobuf wire type {} inside geodata entry",
                                    ewt
                                ));
                            }
                        }
                    }
                    if pos < entry_end {
                        let rem = entry_end - pos;
                        skip_bytes(reader, &mut pos, rem, entry_end)?;
                    }
                } else {
                    skip_bytes(reader, &mut pos, len, total_len)?;
                }
            }
            _ => {
                return Err(format!("invalid protobuf wire type {}", wire_type));
            }
        }
    }

    if codes.is_empty() {
        return Err("no geodata entries found".into());
    }
    Ok(codes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut n: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (n & 0x7f) as u8;
            n >>= 7;
            if n != 0 {
                b |= 0x80;
            }
            out.push(b);
            if n == 0 {
                break;
            }
        }
    }

    fn encode_geodata_entries(codes: &[&str]) -> Vec<u8> {
        let mut root = Vec::new();
        for code in codes {
            let mut entry = Vec::new();
            // field 1 (country_code), wire type 2
            entry.push(0x0a);
            encode_varint(code.len() as u64, &mut entry);
            entry.extend_from_slice(code.as_bytes());
            // field 2 (dummy domain/cidr payload), wire type 2
            entry.push(0x12);
            encode_varint(4, &mut entry);
            entry.extend_from_slice(b"test");

            // top-level field 1 (entry), wire type 2
            root.push(0x0a);
            encode_varint(entry.len() as u64, &mut root);
            root.extend_from_slice(&entry);
        }
        root
    }

    #[test]
    fn parses_valid_synthetic_and_rejects_corrupt_geodata() {
        let blob = encode_geodata_entries(&["private", "CATEGORY-RU", "tld-ru"]);
        let codes = parse_geodata_codes_bytes(&blob).expect("valid protobuf");
        assert!(codes.contains("PRIVATE"));
        assert!(codes.contains("CATEGORY-RU"));
        assert!(codes.contains("TLD-RU"));
        assert!(!codes.contains("RU"));

        assert!(parse_geodata_codes_bytes(&[]).is_err());
        assert!(parse_geodata_codes_bytes(b"<!DOCTYPE html><html>404</html>").is_err());
        assert!(parse_geodata_codes_bytes(b"{\"error\":\"rate limited\"}").is_err());
        assert!(parse_geodata_codes_bytes(b"Not Found").is_err());
        // Truncated entry must fail with EOF
        assert!(parse_geodata_codes_bytes(&blob[..blob.len() - 3]).is_err());
    }

    #[test]
    fn parses_bundled_geoip_and_geosite_dat_when_present() {
        let bin_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
        let geosite = bin_dir.join("geosite.dat");
        if geosite.is_file() {
            let codes = parse_geodata_codes_file(&geosite).expect("bundled geosite.dat");
            assert!(codes.contains("PRIVATE"));
            assert!(codes.contains("CATEGORY-RU"));
            assert!(codes.contains("TLD-RU"));
            assert!(!codes.contains("RU"), "standard v2fly geosite.dat has no bare RU code");
        }
        let geoip = bin_dir.join("geoip.dat");
        if geoip.is_file() {
            let codes = parse_geodata_codes_file(&geoip).expect("bundled geoip.dat");
            assert!(codes.contains("PRIVATE"));
            assert!(codes.contains("RU"));
        }
    }
}
