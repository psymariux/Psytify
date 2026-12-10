//! A playlist's own image: what the client checks before sending it, how it is sent and which
//! address a frontend draws.
//!
//! The server is the authority (`docs/BACKEND.md`, "Playlist covers"): it sniffs, decodes, orients,
//! strips, fits and re-encodes the image as WebP. The checks here are for the person's comfort only:
//! a file that is empty, too heavy or plainly not an image is refused at once, without a round trip.
//! Nothing here decodes pixels; the preview goes through [`crate::artwork`].

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// The largest file the server takes (the whole request), and so the largest the client sends.
pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

/// An image format the server is told about, found from the file's first bytes (never from its name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    WebP,
    Gif,
    Bmp,
    /// The server may not support it (it answers `415 unsupported_type`).
    Avif,
    /// As [`ImageKind::Avif`].
    Heic,
}

impl ImageKind {
    /// The `Content-Type` of the request body: the image's own for the formats the server names,
    /// `application/octet-stream` for the rest (AVIF, HEIC), which it sniffs all the same.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::WebP => "image/webp",
            Self::Gif => "image/gif",
            Self::Bmp => "image/bmp",
            Self::Avif | Self::Heic => "application/octet-stream",
        }
    }

    /// The format's name, for the person to read («PNG», «WebP»).
    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::WebP => "WebP",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Avif => "AVIF",
            Self::Heic => "HEIC",
        }
    }

    /// The core's image decoder reads it, so a preview can be drawn. AVIF and HEIC are sent without one.
    pub fn previewable(self) -> bool {
        !matches!(self, Self::Avif | Self::Heic)
    }
}

/// The bytes of a chosen image, shared between the command, the job and the frontend without copies.
/// `Debug` shows the length only: an image is never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct CoverImage(Arc<[u8]>);

impl CoverImage {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Arc::from(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for CoverImage {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

impl fmt::Debug for CoverImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CoverImage({} B)", self.0.len())
    }
}

/// What the server answers to `PUT …/cover`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CoverReceipt {
    pub cover_url: String,
    pub cover_version: u64,
}

/// A playlist's own image as the library keeps it: the address the server gave and its version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistCover {
    pub url: String,
    #[serde(default)]
    pub version: u64,
}

impl PlaylistCover {
    /// The address a frontend asks the core to draw: the server's one, with the version added, so a
    /// replaced image is never taken from a cache (the address changes even if the server's did not).
    pub fn art_url(&self) -> String {
        let join = if self.url.contains('?') { '&' } else { '?' };
        format!("{}{join}v={}", self.url, self.version)
    }
}

impl From<CoverEntry> for PlaylistCover {
    fn from(entry: CoverEntry) -> Self {
        Self { url: entry.cover_url, version: entry.cover_version }
    }
}

impl From<CoverReceipt> for PlaylistCover {
    fn from(receipt: CoverReceipt) -> Self {
        Self { url: receipt.cover_url, version: receipt.cover_version }
    }
}

/// One line of `GET /v1/me/playlist-covers`: which playlist, and the image it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverEntry {
    pub playlist_id: uuid::Uuid,
    pub cover_url: String,
    pub cover_version: u64,
}

/// The entries of the `playlist-covers` answer. The shape is read defensively: anything that is not a JSON
/// array gives none, and an element that lacks a valid id, an address or a version is skipped.
pub fn entries_of(body: &str) -> Vec<CoverEntry> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let playlist_id = item.get("playlist_id")?.as_str()?.parse().ok()?;
            let cover_url = item.get("cover_url")?.as_str()?.to_owned();
            let cover_version = item.get("cover_version").and_then(serde_json::Value::as_u64).unwrap_or(0);
            (!cover_url.is_empty()).then_some(CoverEntry { playlist_id, cover_url, cover_version })
        })
        .collect()
}

/// The machine code in an error body, if the body is JSON with a plain string `error` (or `code`): used
/// only for a status the client has no code for. Anything else is an empty code.
pub fn code_in_body(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return String::new() };
    ["error", "code"]
        .iter()
        .find_map(|key| value.get(key).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .unwrap_or_default()
}

/// The format of `bytes`, from the magic bytes. `None` if it is not one the server may take.
pub fn sniff(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(ImageKind::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageKind::Jpeg);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(ImageKind::Gif);
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(ImageKind::WebP);
    }
    if is_bmp(bytes) {
        return Some(ImageKind::Bmp);
    }
    iso_image(bytes)
}

/// `BM`, the two reserved words at zero and a known size of the info header: two letters alone
/// would let a text file through.
fn is_bmp(bytes: &[u8]) -> bool {
    if bytes.len() < 18 || &bytes[..2] != b"BM" || bytes[6..10] != [0; 4] {
        return false;
    }
    matches!(
        u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]),
        12 | 40 | 52 | 56 | 64 | 108 | 124
    )
}

/// AVIF and HEIC are ISO boxes: `ftyp` at 4, then the brands.
fn iso_image(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = size.clamp(16, bytes.len().min(64));
    let major = &bytes[8..12];
    // The compatible brands follow the minor version (bytes 12..16), four letters each.
    let (compatible, _) = bytes[16..end].as_chunks::<4>();
    let brands = std::iter::once(major).chain(compatible.iter().map(<[u8; 4]>::as_slice));
    let mut heic = false;
    for brand in brands {
        match brand {
            b"avif" | b"avis" => return Some(ImageKind::Avif),
            b"heic" | b"heix" | b"hevc" | b"hevx" => heic = true,
            _ => {}
        }
    }
    heic.then_some(ImageKind::Heic)
}

/// The checks before sending, for the person's comfort: not empty, not over the limit, an image to
/// look at. The server repeats them and decides.
pub fn check(bytes: &[u8]) -> Result<ImageKind, AppError> {
    if bytes.is_empty() {
        return Err(AppError::ImageNotSupported);
    }
    if bytes.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::ImageTooLarge);
    }
    sniff(bytes).ok_or(AppError::ImageNotSupported)
}

/// The machine code a status stands for. The server's error body is not final and a proxy in front of it
/// answers `413` with a page, so the status is what the client trusts.
pub fn code_for_status(status: u16) -> &'static str {
    match status {
        400 => "invalid_image",
        403 => "forbidden",
        404 => "not_found",
        413 => "too_large",
        415 => "unsupported_type",
        422 => "too_many_pixels",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png() -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(&[0; 32]);
        bytes
    }

    fn iso(brands: &[&[u8; 4]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&((16 + 4 * (brands.len() - 1)) as u32).to_be_bytes());
        bytes.extend_from_slice(b"ftyp");
        bytes.extend_from_slice(brands[0]);
        bytes.extend_from_slice(&[0; 4]);
        for brand in &brands[1..] {
            bytes.extend_from_slice(*brand);
        }
        bytes.extend_from_slice(&[0; 32]);
        bytes
    }

    #[test]
    fn the_format_comes_from_the_first_bytes() {
        assert_eq!(sniff(&png()), Some(ImageKind::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]), Some(ImageKind::Jpeg));
        assert_eq!(sniff(b"GIF89a\x01\x00\x01\x00"), Some(ImageKind::Gif));
        assert_eq!(sniff(b"GIF87a\x01\x00\x01\x00"), Some(ImageKind::Gif));
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), Some(ImageKind::WebP));
        let mut bmp = b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0".to_vec();
        bmp.extend_from_slice(&40u32.to_le_bytes());
        assert_eq!(sniff(&bmp), Some(ImageKind::Bmp));
        assert_eq!(sniff(&iso(&[b"avif", b"mif1"])), Some(ImageKind::Avif));
        assert_eq!(sniff(&iso(&[b"mif1", b"avif"])), Some(ImageKind::Avif));
        assert_eq!(sniff(&iso(&[b"heic", b"mif1"])), Some(ImageKind::Heic));
    }

    #[test]
    fn what_is_not_an_image_is_not_taken_for_one() {
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"), None);
        assert_eq!(sniff(b"%PDF-1.7 ....................."), None);
        assert_eq!(sniff(b"BM is the start of a text file"), None, "two letters alone are not a bitmap");
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), None, "a RIFF audio file is not WebP");
        assert_eq!(sniff(&iso(&[b"isom", b"mp41"])), None, "a video is not an image");
        assert_eq!(sniff(b"\x89PNG"), None, "a truncated signature");
    }

    #[test]
    fn the_name_does_not_matter_only_the_content() {
        // A text file called cover.png is refused: the caller never sees the name here at all.
        assert_eq!(check(b"just some text, no image").unwrap_err(), AppError::ImageNotSupported);
    }

    #[test]
    fn the_checks_catch_empty_heavy_and_foreign_files() {
        assert_eq!(check(&[]).unwrap_err(), AppError::ImageNotSupported);
        assert_eq!(check(&png()).unwrap(), ImageKind::Png);
        let mut heavy = png();
        heavy.resize(MAX_UPLOAD_BYTES, 0);
        assert_eq!(check(&heavy).unwrap(), ImageKind::Png, "exactly the limit is fine");
        heavy.push(0);
        assert_eq!(check(&heavy).unwrap_err(), AppError::ImageTooLarge);
    }

    #[test]
    fn the_body_travels_with_the_images_own_content_type() {
        assert_eq!(ImageKind::Png.mime(), "image/png");
        assert_eq!(ImageKind::Jpeg.mime(), "image/jpeg");
        assert_eq!(ImageKind::WebP.mime(), "image/webp");
        assert_eq!(ImageKind::Gif.mime(), "image/gif");
        assert_eq!(ImageKind::Bmp.mime(), "image/bmp");
        assert_eq!(ImageKind::Avif.mime(), "application/octet-stream");
        assert_eq!(ImageKind::Heic.mime(), "application/octet-stream");
    }

    #[test]
    fn the_art_address_carries_the_version() {
        let cover = PlaylistCover { url: "/v1/playlist-covers/ab12.webp".into(), version: 3 };
        assert_eq!(cover.art_url(), "/v1/playlist-covers/ab12.webp?v=3");
        let with_query = PlaylistCover { url: "https://x.org/c.webp?w=1".into(), version: 4 };
        assert_eq!(with_query.art_url(), "https://x.org/c.webp?w=1&v=4");
        let again = PlaylistCover { version: 4, ..cover.clone() };
        assert_ne!(cover.art_url(), again.art_url(), "a replaced image is another address");
    }

    #[test]
    fn a_status_without_a_body_still_has_a_code() {
        assert_eq!(code_for_status(413), "too_large");
        assert_eq!(code_for_status(415), "unsupported_type");
        assert_eq!(code_for_status(422), "too_many_pixels");
        assert_eq!(code_for_status(400), "invalid_image");
        assert_eq!(code_for_status(500), "");
    }

    #[test]
    fn the_list_of_covers_is_read_defensively() {
        let id = "00000000-0000-0000-0000-000000000005";
        let ok = format!(
            r#"[{{"playlist_id":"{id}","cover_url":"/v1/user-media/covers/a.webp","cover_version":3}}]"#
        );
        let entries = entries_of(&ok);
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].playlist_id, entries[0].cover_version), (uuid::Uuid::from_u128(5), 3));
        for odd in
            ["", "null", "{}", "[1,2]", r#"[{"playlist_id":5}]"#, r#"[{"playlist_id":"x","cover_url":"/a"}]"#]
        {
            assert!(entries_of(odd).is_empty(), "{odd}");
        }
        let no_version = format!(r#"[{{"playlist_id":"{id}","cover_url":"/a.webp"}}]"#);
        assert_eq!(entries_of(&no_version)[0].cover_version, 0, "a missing version is zero, not a failure");
    }

    #[test]
    fn a_machine_code_is_taken_from_a_body_only_when_it_is_a_plain_string() {
        assert_eq!(code_in_body(r#"{"error":"rate_limited"}"#), "rate_limited");
        assert_eq!(code_in_body(r#"{"code":"too_large"}"#), "too_large");
        assert_eq!(code_in_body(r#"{"error":{"x":1}}"#), "");
        assert_eq!(code_in_body("<html>"), "");
        assert_eq!(code_in_body(""), "");
    }

    #[test]
    fn an_image_is_never_printed() {
        assert_eq!(format!("{:?}", CoverImage::new(vec![1, 2, 3])), "CoverImage(3 B)");
    }
}
