//! A playlist's own image on the desktop (D-026): choosing the file, what is read and checked before the
//! preview, and the preview itself.
//!
//! The playlist page asks for a file with the system's picker (`App::prompt_for_paths`: the portal on Linux,
//! the native panel elsewhere), reads it off the UI thread, checks it for the person's comfort
//! (`playlist_cover::check`: size, signature) and has the core decode a preview. The result, a [`Picked`],
//! goes to `PlaylistDialog` (`DialogRequest::Cover`), which shows it in the playlist art's shape and sends
//! it to the server when the person confirms. The server stays the authority: it converts to WebP and
//! may still refuse (`SocialView::cover`).
//!
//! The test data (feature `fixtures`) can stand in for the picker: `PSYTIFY_COVER_PICK=<file>` is the file
//! «Cambia immagine…» opens, so the flow can be walked without a portal.

use std::path::Path;
use std::sync::Arc;

use gpui::{App, AppContext, AsyncApp, Entity, PathPromptOptions, RenderImage, SharedString};
use psytify_core::error::AppError;
use psytify_core::playlist_cover::{self, CoverImage, ImageKind, MAX_UPLOAD_BYTES};

use crate::core_model::CoreModel;

/// The test data's stand-in for the picker: the file it «picks».
#[cfg(feature = "fixtures")]
pub const PICK_ENV: &str = "PSYTIFY_COVER_PICK";

/// A file the person chose, checked, with its preview.
#[derive(Clone, Debug)]
pub struct Picked {
    pub image: CoverImage,
    pub kind: ImageKind,
    /// The image decoded and centre-cropped square, as the playlist art will draw it. `None` for a format
    /// the app cannot draw (the server converts it all the same).
    pub preview: Option<Arc<RenderImage>>,
}

impl PartialEq for Picked {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.image == other.image
    }
}

impl Eq for Picked {}

impl Picked {
    /// «PNG · 1,2 MB»: what the file is, in the dialog's mono line.
    pub fn facts(&self) -> SharedString {
        format!("{} · {}", self.kind.label(), crate::format::size(self.image.bytes().len() as u64)).into()
    }
}

/// Opens the picker and reads what the person chose: `Ok(None)` if they closed it, `Err` with the message to
/// show if the picker would not open or the file is not usable.
pub async fn choose(core: &Entity<CoreModel>, cx: &mut AsyncApp) -> Result<Option<Picked>, AppError> {
    let Some(path) = pick_path(cx).await? else { return Ok(None) };
    let bytes = cx.background_spawn(async move { read(&path) }).await?;
    let kind = playlist_cover::check(&bytes)?;
    let image = CoverImage::new(bytes);
    let preview = preview(core, &image, kind, cx).await;
    Ok(Some(Picked { image, kind, preview }))
}

/// The path of the file: the system's picker (one file), or the test data's fixed file.
async fn pick_path(cx: &mut AsyncApp) -> Result<Option<std::path::PathBuf>, AppError> {
    #[cfg(feature = "fixtures")]
    if let Some(path) = std::env::var_os(PICK_ENV) {
        return Ok(Some(path.into()));
    }
    let receiver = cx.update(|cx: &mut App| {
        cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Scegli un'immagine per la playlist".into()),
        })
    });
    match receiver.await {
        Ok(Ok(Some(paths))) => Ok(paths.into_iter().next()),
        // Closed without choosing.
        Ok(Ok(None)) | Err(_) => Ok(None),
        // The picker could not open (no portal on this desktop).
        Ok(Err(_)) => Err(AppError::FilePickerUnavailable),
    }
}

/// The file's bytes, after looking at its length: a file over the limit is not read at all.
fn read(path: &Path) -> Result<Vec<u8>, AppError> {
    let length = std::fs::metadata(path).map_err(|_| AppError::FileUnreadable)?.len();
    if length > MAX_UPLOAD_BYTES as u64 {
        return Err(AppError::ImageTooLarge);
    }
    std::fs::read(path).map_err(|_| AppError::FileUnreadable)
}

/// The preview texture: the core decodes (off the UI thread), the texture is made here.
async fn preview(
    core: &Entity<CoreModel>,
    image: &CoverImage,
    kind: ImageKind,
    cx: &mut AsyncApp,
) -> Option<Arc<RenderImage>> {
    if !kind.previewable() {
        return None;
    }
    let receiver = core.read_with(cx, |model, _| model.preview_image(image.clone()));
    let pixels = receiver?.await.ok()??;
    crate::covers::square_texture(pixels.side, &pixels.rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("psytify-cover-test-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_file_over_the_limit_is_refused_without_being_read() {
        let path = temp("big", &vec![0u8; MAX_UPLOAD_BYTES + 1]);
        assert_eq!(read(&path), Err(AppError::ImageTooLarge));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_that_is_there_is_read_and_one_that_is_not_is_unreadable() {
        let path = temp("small", b"\x89PNG\r\n\x1a\n");
        assert_eq!(read(&path).unwrap().len(), 8);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read(&path), Err(AppError::FileUnreadable));
    }

    #[test]
    fn the_facts_name_the_format_and_the_weight() {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.resize(1_300_000, 0);
        let picked = Picked { image: CoverImage::new(bytes), kind: ImageKind::Png, preview: None };
        assert_eq!(picked.facts().as_ref(), "PNG · 1,3 MB");
    }
}
