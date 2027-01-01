//! L'icône du programme, `assets/app/kyftopo.ico`, d'après ses trois dessins (planche 6A). `cargo xtask icone`.

use crate::images::root;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};
use std::error::Error;

const FOLDER: &str = "assets/app";
const FILE: &str = "kyftopo.ico";
/// Les tailles que Windows demande, de la liste de l'Explorateur à ses très grandes icônes, aux échelles de 100 à 200 %.
const SIDES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 96, 256];
/// À partir de là, l'image est en PNG, plus petite. En dessous, tout programme sait la lire telle quelle.
const PNG_FROM: u32 = 256;

/// Écrit l'icône.
pub fn run() -> Result<(), Box<dyn Error>> {
    let path = root().join(FOLDER).join(FILE);
    let images = SIDES
        .into_iter()
        .map(|side| encode(&draw(side)?))
        .collect::<Result<Vec<_>, _>>()?;
    std::fs::write(&path, join(&images)?)?;
    println!("{} : {} tailles", path.display(), images.len());
    Ok(())
}

/// Le dessin fait pour cette taille.
const fn source(side: u32) -> &'static str {
    match side {
        0..=20 => "kyftopo-16.svg",
        21..=56 => "kyftopo-32.svg",
        _ => "kyftopo-256.svg",
    }
}

fn draw(side: u32) -> Result<Pixmap, Box<dyn Error>> {
    let text = std::fs::read_to_string(root().join(FOLDER).join(source(side)))?;
    let tree = Tree::from_str(&text, &Options::default(), &Resolvers::default())?;
    let mut pixels = Pixmap::new(side, side).ok_or("taille refusée")?;
    let scale = side as f32 / tree.size().width();
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
    Ok(pixels)
}

/// Une image, telle qu'un fichier `.ico` la contient.
fn encode(pixels: &Pixmap) -> Result<Vec<u8>, Box<dyn Error>> {
    let side = pixels.width();
    if side >= PNG_FROM {
        return Ok(pixels.encode_png()?);
    }
    // BITMAPINFOHEADER. La hauteur compte aussi le masque, qui suit l'image.
    let mut image = Vec::new();
    image.extend(40_u32.to_le_bytes());
    image.extend(side.to_le_bytes());
    image.extend((side * 2).to_le_bytes());
    image.extend(1_u16.to_le_bytes());
    image.extend(32_u16.to_le_bytes());
    image.extend([0; 24]);
    let width = usize::try_from(side)?;
    // De bas en haut.
    for row in pixels.pixels().chunks_exact(width).rev() {
        for pixel in row {
            let color = pixel.demultiply();
            image.extend([color.blue(), color.green(), color.red(), color.alpha()]);
        }
    }
    // Un bit par point, à 1 là où rien n'est dessiné, et des lignes de quatre octets en quatre octets.
    for row in pixels.pixels().chunks_exact(width).rev() {
        let mut bits = vec![0_u8; width.div_ceil(32) * 4];
        for (at, _) in row.iter().enumerate().filter(|(_, pixel)| pixel.alpha() == 0) {
            bits[at / 8] |= 0x80 >> (at % 8);
        }
        image.extend(bits);
    }
    Ok(image)
}

fn join(images: &[Vec<u8>]) -> Result<Vec<u8>, Box<dyn Error>> {
    let count = u16::try_from(images.len())?;
    let mut file = Vec::new();
    for half in [0, 1, count] {
        file.extend(half.to_le_bytes());
    }
    let mut start = 6 + 16 * u32::from(count);
    for (side, image) in SIDES.into_iter().zip(images) {
        // 256 s'écrit 0.
        let side = u8::try_from(side).unwrap_or(0);
        file.extend([side, side, 0, 0]);
        file.extend(1_u16.to_le_bytes());
        file.extend(32_u16.to_le_bytes());
        let size = u32::try_from(image.len())?;
        file.extend(size.to_le_bytes());
        file.extend(start.to_le_bytes());
        start += size;
    }
    file.extend(images.iter().flatten());
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un dessin changé sans refaire l'icône se verrait ici. Un écart d'un cran par couleur est permis : tous les processeurs n'arrondissent pas
    /// de la même façon.
    #[test]
    fn l_icone_est_celle_de_ses_dessins() {
        let file = std::fs::read(root().join(FOLDER).join(FILE)).unwrap();
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        for (at, side) in SIDES.into_iter().enumerate() {
            let entry = 6 + 16 * at;
            let stored = &file[word(entry + 12)..][..word(entry + 8)];
            let drawn = draw(side).unwrap();
            let (stored, drawn) = if side >= PNG_FROM {
                let stored = Pixmap::decode_png(stored).unwrap();
                (stored.data().to_vec(), drawn.data().to_vec())
            } else {
                (stored.to_vec(), encode(&drawn).unwrap())
            };
            assert_eq!(stored.len(), drawn.len(), "{side}");
            let far = stored
                .iter()
                .zip(&drawn)
                .filter(|(a, b)| a.abs_diff(**b) > 1)
                .count();
            assert_eq!(far, 0, "{side} : refaire l'icône avec `cargo xtask icone`");
        }
    }
}
