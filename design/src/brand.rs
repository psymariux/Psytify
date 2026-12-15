//! Service and provider brand marks (GitHub, Google, Discord, Spotify, YouTube) as monochrome SVG:
//! the only vector exception to the pixel rule (art direction, «Sign-in logos»). Source and licence in
//! `design/assets/brands/README.md` (Simple Icons, CC0 1.0). The frontend tints them with the label or
//! surface colour.

pub const GITHUB: &[u8] = include_bytes!("../assets/brands/github.svg");
pub const GOOGLE: &[u8] = include_bytes!("../assets/brands/google.svg");
pub const DISCORD: &[u8] = include_bytes!("../assets/brands/discord.svg");
pub const SPOTIFY: &[u8] = include_bytes!("../assets/brands/spotify.svg");
pub const YOUTUBE: &[u8] = include_bytes!("../assets/brands/youtube.svg");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_are_single_color_svgs() {
        for mark in [GITHUB, GOOGLE, DISCORD, SPOTIFY, YOUTUBE] {
            let text = std::str::from_utf8(mark).unwrap_or_default();
            assert!(text.starts_with("<svg"), "un SVG");
            assert!(text.contains("fill=\"#ffffff\""), "bianco, da tingere");
        }
    }
}
