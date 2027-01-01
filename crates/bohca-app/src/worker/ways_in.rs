//! Shortcuts to games and the list on the taskbar icon, with a picture for each.
use super::{Game, Path, PathBuf, Result};
use anyhow::Context;
use bohca_core::ArtworkKind;
use bohca_platform_windows::shortcuts::{self, Place, Recent};
use image::{DynamicImage, ImageFormat, RgbaImage, imageops};

const SIZE: u32 = 256;

pub(super) fn create(
    root: &Path,
    data_dir: Option<&Path>,
    game: &Game,
    place: Place,
) -> Result<PathBuf> {
    let icon = icon(root, game);
    shortcuts::create(place, &game.id, &game.title, icon.as_deref(), data_dir)
}

pub(super) fn show(root: &Path, data_dir: Option<&Path>, games: &[Game]) -> Result<()> {
    let games: Vec<Recent> = (games.iter())
        .map(|game| Recent {
            id: game.id.clone(),
            title: game.title.clone(),
            icon: icon(root, game),
        })
        .collect();
    shortcuts::show_recent(&games, data_dir)
}

/// The game's picture as Windows wants it. Without one it is the one of BOHCA.
fn icon(root: &Path, game: &Game) -> Option<PathBuf> {
    let picture = [ArtworkKind::Icon, ArtworkKind::Grid]
        .iter()
        .find_map(|kind| game.assets.iter().find(|asset| asset.kind == *kind))?;
    let file = root.join("shortcuts").join(format!("{}.ico", game.id));
    let written = |path: &Path| path.metadata().and_then(|about| about.modified()).ok();
    if written(&file).is_some_and(|ours| written(&picture.path).is_some_and(|it| it <= ours)) {
        return Some(file);
    }
    match draw(&picture.path, &file) {
        Ok(()) => Some(file),
        Err(error) => {
            tracing::warn!(error = %format!("{error:#}"), "No icon for a shortcut");
            None
        }
    }
}

fn draw(picture: &Path, file: &Path) -> Result<()> {
    let picture = image::ImageReader::open(picture)?
        .with_guessed_format()?
        .decode()?
        .thumbnail(SIZE, SIZE)
        .into_rgba8();
    let mut square = RgbaImage::new(SIZE, SIZE);
    let (left, top) = (
        i64::from((SIZE - picture.width()) / 2),
        i64::from((SIZE - picture.height()) / 2),
    );
    imageops::overlay(&mut square, &picture, left, top);
    std::fs::create_dir_all(file.parent().context("no folder")?)?;
    DynamicImage::ImageRgba8(square).save_with_format(file, ImageFormat::Ico)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tall_picture_becomes_a_square_icon() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (picture, file) = (folder.path().join("a.png"), folder.path().join("b/c.ico"));
        RgbaImage::from_pixel(300, 600, image::Rgba([200, 10, 10, 255])).save(&picture)?;
        draw(&picture, &file)?;
        let icon = image::open(&file)?.into_rgba8();
        assert_eq!(icon.dimensions(), (256, 256));
        assert_eq!(icon.get_pixel(0, 128).0[3], 0);
        assert_eq!(icon.get_pixel(128, 128).0[0], 200);
        Ok(())
    }
}
