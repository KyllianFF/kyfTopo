//! Le plan entier en image, tel qu'il se voit à 100 %.
//!
//! Le zoom décide de ce qui s'écrit et de sa place ; la densité, du nombre de pixels. Une image deux fois plus dense montre les mêmes
//! étiquettes, plus nettes. Le PNG se dessine bande par bande : la mémoire ne dépend pas de sa hauteur, et l'on peut s'arrêter en chemin.

use crate::svg::{self, Look};
use crate::{MAX_PIXELS, RenderError};
use kyf_scene::theme::Theme;
use kyf_scene::{Point, Rect, Scene, Shape, Token, View};
use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::Tree;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// Le zoom de l'image : celui où le plan dit les noms, les adresses et les VLAN entiers.
const ZOOM: f64 = 1.0;
/// Entre le plan et le bord de l'image, à 100 %.
pub(crate) const MARGIN: f64 = 24.0;
/// Hauteur d'une bande, en pixels.
const BAND: u32 = 256;
/// Bandes dessinées à la fois, au plus.
const THREADS: usize = 8;

/// Cadres de zones dessinés d'un seul tenant, au plus : ils couvrent souvent toute l'image, et l'on ne s'arrête qu'entre deux morceaux.
const FRAMES: usize = 200;
/// Entre deux questions pendant que des bandes se dessinent.
const ASKS: Duration = Duration::from_millis(20);

/// Ce qu'il y a derrière le plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ground {
    /// La couleur du plan.
    Plan,
    /// Rien. Un texte garde son fond : aucun câble ne le traverse.
    Nothing,
}

/// Des pixels, de gauche à droite puis de haut en bas : rouge, vert, bleu et opacité, celle-ci déjà appliquée aux trois autres.
#[derive(Clone, PartialEq, Eq)]
pub struct Pixels {
    /// Combien en largeur, puis en hauteur.
    pub size: (u32, u32),
    /// Leurs valeurs.
    pub values: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pixels")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Un plan entier et la place qu'il prend.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    scene: &'a Scene,
    view: View,
    size: (u32, u32),
    theme: Theme,
    ground: Ground,
    pale: &'a [bool],
}

impl<'a> Picture<'a> {
    /// Le cadre autour de tout ce qui se voit. `None` si rien ne se voit.
    pub fn new(scene: &'a Scene, theme: Theme, ground: Ground) -> Option<Self> {
        let flat = View {
            zoom: ZOOM,
            origin: Point::default(),
        };
        let Rect { min, max } = scene.on_screen(&flat)?;
        // Un coin sur un pixel entier : les traits se posent sur les pixels comme à l'écran.
        let origin = Point::new((min.x - MARGIN).floor(), (min.y - MARGIN).floor());
        let side = |from: f64, to: f64| (to + MARGIN - from).ceil().max(1.0) as u32;
        Some(Self {
            scene,
            view: View { zoom: ZOOM, origin },
            size: (side(origin.x, max.x), side(origin.y, max.y)),
            theme,
            ground,
            pale: &[],
        })
    }

    /// La même, où pâlissent ces éléments de la scène : pour chacun, vrai ou faux. Vide : aucun.
    pub fn paling(self, pale: &'a [bool]) -> Self {
        Self { pale, ..self }
    }

    /// Largeur et hauteur à 100 %.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Le SVG. Ses textes restent des textes, et leurs polices y sont jointes.
    pub fn svg(&self) -> String {
        self.write(true)
    }

    /// Ce que le SVG a entre ses balises, sans police : de quoi le poser dans une feuille.
    pub(crate) fn body(&self) -> String {
        svg::inside(&self.write(false)).to_owned()
    }

    fn write(&self, is_file: bool) -> String {
        let look = Look {
            theme: self.theme,
            has_ground: self.ground == Ground::Plan,
            is_file,
        };
        svg::write(self.scene, &self.view, self.size, look, self.pale)
    }

    /// Prêt à donner des pixels. `stops` : vrai arrête tout.
    ///
    /// # Errors
    /// [`RenderError::Stopped`] ; le reste serait un défaut du programme.
    pub fn ink(&self, stops: &dyn Fn() -> bool) -> Result<Ink, RenderError> {
        let items = self.scene.items.iter();
        let frames = items.filter(|item| matches!(item.shape, Shape::Area(_)));
        let most = if frames.count() > FRAMES {
            FRAMES
        } else {
            svg::LINES
        };
        self.cut(most, stops)
    }

    /// Pareil, lu en morceaux de tant de lignes.
    fn cut(&self, most: usize, stops: &dyn Fn() -> bool) -> Result<Ink, RenderError> {
        let (svg, closed) = (self.write(false), "</svg>\n");
        // Le fond vient après les dessins du catalogue : il n'est que dans le premier morceau.
        let from = svg.find(svg::DRAWN).map_or(0, |at| at + svg::DRAWN.len());
        let plan = from..svg.len().saturating_sub(closed.len()).max(from);
        let trees = svg::read(&svg, plan, closed, most, stops)?;
        let [red, green, blue] = self.theme.color(Token::Plan);
        Ok(Ink {
            trees,
            size: self.size,
            ground: match self.ground {
                Ground::Plan => Color::from_rgba8(red, green, blue, 255),
                Ground::Nothing => Color::TRANSPARENT,
            },
        })
    }
}

/// Une image lue, à dessiner à la densité que l'on veut.
pub struct Ink {
    /// Posés l'un sur l'autre.
    trees: Vec<Tree>,
    size: (u32, u32),
    ground: Color,
}

impl Ink {
    /// Une feuille : ce dessin, sur du blanc.
    pub(crate) fn on_paper(trees: Vec<Tree>, size: (u32, u32)) -> Self {
        let [red, green, blue] = Theme::Light.color(Token::Plan);
        Self {
            trees,
            size,
            ground: Color::from_rgba8(red, green, blue, 255),
        }
    }

    /// Sa taille en pixels, à cette densité. 1 : celle du plan à 100 %.
    pub fn size(&self, density: f64) -> (u32, u32) {
        let side = |side: u32| (f64::from(side) * density).round().max(1.0) as u32;
        (side(self.size.0), side(self.size.1))
    }

    /// Une bande de l'image : `height` lignes de pixels à partir de `top`. `halts` est regardé entre deux morceaux.
    fn band(
        &self,
        size: (u32, u32),
        (top, height): (u32, u32),
        halts: &AtomicBool,
    ) -> Result<Pixmap, RenderError> {
        let mut pixels = Pixmap::new(size.0, height).ok_or(RenderError::Size)?;
        pixels.fill(self.ground);
        // Chaque côté a son échelle : l'arrondi au pixel ne laisse pas de bord vide.
        let scale = |pixels: u32, side: u32| f64::from(pixels) / f64::from(side);
        let (across, down) = (scale(size.0, self.size.0), scale(size.1, self.size.1));
        let place = Transform::from_row(across as f32, 0.0, 0.0, down as f32, 0.0, -(top as f32));
        for tree in &self.trees {
            if halts.load(Ordering::Relaxed) {
                return Err(RenderError::Stopped);
            }
            resvg::render(tree, place, &mut pixels.as_mut());
        }
        Ok(pixels)
    }

    /// Dessine l'image de haut en bas, plusieurs bandes à la fois, et les donne dans l'ordre. `stops` dit s'il faut s'arrêter.
    fn bands(
        &self,
        size: (u32, u32),
        stops: &dyn Fn() -> bool,
        mut give: impl FnMut(Pixmap) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        if u64::from(size.0) * u64::from(size.1) > MAX_PIXELS {
            return Err(RenderError::Size);
        }
        let threads = std::thread::available_parallelism().map_or(1, NonZero::get);
        let tops: Vec<u32> = (0..size.1).step_by(BAND as usize).collect();
        let halts = AtomicBool::new(false);
        for tops in tops.chunks(threads.min(THREADS)) {
            if stops() {
                return Err(RenderError::Stopped);
            }
            let draw = |top: u32| self.band(size, (top, BAND.min(size.1 - top)), &halts);
            let done: Vec<Result<Pixmap, RenderError>> = std::thread::scope(|scope| {
                // Personne n'y écrit : elle se ferme quand le dernier fil a fini.
                let (busy, all_done) = channel::<()>();
                let start = |top: &u32| {
                    let (top, busy) = (*top, busy.clone());
                    let draw = move || {
                        let _busy = busy;
                        draw(top)
                    };
                    (top, std::thread::Builder::new().spawn_scoped(scope, draw))
                };
                let all: Vec<_> = tops.iter().map(start).collect();
                drop(busy);
                while all_done.recv_timeout(ASKS) == Err(RecvTimeoutError::Timeout) {
                    if stops() {
                        halts.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                // Un fil qui ne part pas ou qui échoue : sa bande se dessine ici.
                let bands = all.into_iter().map(|(top, thread)| {
                    let done = thread.ok().and_then(|thread| thread.join().ok());
                    done.unwrap_or_else(|| draw(top))
                });
                bands.collect()
            });
            if halts.load(Ordering::Relaxed) {
                return Err(RenderError::Stopped);
            }
            for band in done {
                give(band?)?;
            }
        }
        Ok(())
    }

    /// Le PNG à cette densité. `stops` est demandé pendant le dessin : vrai arrête tout. Le fichier n'a que ses pixels : ni texte, ni date.
    ///
    /// # Errors
    /// [`RenderError::Size`] au-delà de [`MAX_PIXELS`], avant de réserver la mémoire ; [`RenderError::Stopped`] ; le reste serait un défaut
    /// du programme.
    pub fn png(&self, density: f64, stops: &dyn Fn() -> bool) -> Result<Vec<u8>, RenderError> {
        let size = self.size(density);
        let is_opaque = self.ground.is_opaque();
        let failed = |error: png::EncodingError| RenderError::Png(error.to_string());
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, size.0, size.1);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_color(if is_opaque {
            png::ColorType::Rgb
        } else {
            png::ColorType::Rgba
        });
        let mut writer = encoder.write_header().map_err(failed)?;
        let mut stream = writer.stream_writer().map_err(failed)?;
        let mut row = Vec::new();
        self.bands(size, stops, |band| {
            row.clear();
            if is_opaque {
                row.extend(
                    band.data()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|pixel| &pixel[..3]),
                );
            } else {
                row.extend(band.take_demultiplied());
            }
            let put = std::io::Write::write_all(&mut stream, &row);
            put.map_err(|error| RenderError::Png(error.to_string()))
        })?;
        stream.finish().map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(bytes)
    }

    /// Les pixels de la même image, pour l'écran.
    ///
    /// # Errors
    /// Comme [`Ink::png`].
    pub fn pixels(&self, density: f64, stops: &dyn Fn() -> bool) -> Result<Pixels, RenderError> {
        let size = self.size(density);
        let mut values = Vec::new();
        self.bands(size, stops, |band| {
            values.extend_from_slice(band.data());
            Ok(())
        })?;
        Ok(Pixels { size, values })
    }
}

#[cfg(test)]
mod tests;
