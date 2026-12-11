//! A playlist's own image on Android (D-026): what the app asks of the bridge once the person has chosen a
//! picture with the system's photo picker. The app reads the bytes (it holds the content resolver), the
//! bridge checks them for the person's comfort (size, signature: `psytify_core::playlist_cover`) and has the
//! core decode a preview; `PsytifyCore::set_playlist_cover` then hands the bytes to the core, which sends
//! them to the server. The server stays the authority and answers with the reason when it refuses.

use psytify_core::playlist_cover::{self, CoverImage};

use crate::format;
use crate::media::Cover;

/// What the preview sheet shows of a chosen picture.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CoverPreview {
    /// Why the file cannot be used (in Italian); then nothing else is meaningful and the sheet does not open.
    pub error: Option<String>,
    /// «PNG · 1,2 MB».
    pub facts: String,
    /// The picture centre-cropped square, as the playlist art draws it. `None` for a format the app cannot
    /// draw (the server converts it all the same).
    pub preview: Option<Cover>,
}

impl CoverPreview {
    pub(crate) fn refused(error: &psytify_core::error::AppError) -> Self {
        Self { error: Some(error.to_string()), facts: String::new(), preview: None }
    }

    pub(crate) fn checked(image: &CoverImage) -> Result<(playlist_cover::ImageKind, String), Self> {
        let kind = playlist_cover::check(image.bytes()).map_err(|error| Self::refused(&error))?;
        let facts = format!("{} · {}", kind.label(), format::size(image.bytes().len() as u64));
        Ok((kind, facts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(len: usize) -> CoverImage {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.resize(len, 0);
        CoverImage::new(bytes)
    }

    #[test]
    fn a_picture_gets_its_facts() {
        let (kind, facts) = CoverPreview::checked(&png(1_300_000)).unwrap();
        assert!(kind.previewable());
        assert_eq!(facts, "PNG · 1,3 MB");
    }

    #[test]
    fn a_text_a_heavy_file_and_an_empty_one_are_refused_in_italian() {
        let text = CoverPreview::checked(&CoverImage::new(b"just words".to_vec())).unwrap_err();
        assert!(text.error.unwrap().contains("non è un'immagine"));
        let heavy = CoverPreview::checked(&png(playlist_cover::MAX_UPLOAD_BYTES + 1)).unwrap_err();
        assert_eq!(heavy.error.as_deref(), Some("L'immagine pesa troppo: il limite è 10 MB."));
        assert!(CoverPreview::checked(&CoverImage::new(Vec::new())).is_err());
    }
}
