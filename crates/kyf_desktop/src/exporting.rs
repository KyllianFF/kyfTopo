//! Exporter le schéma (planche 3C) : choisir le format, voir ce qui change et ce que le fichier montre, masquer, puis dire où.
//!
//! Tout se prépare et s'écrit hors du fil de la fenêtre. Le schéma ouvert ne change pas.

use crate::asking::{self, heading, own_list};
use crate::canvas::viewer::Viewer;
use crate::importing::{at_right, into_view, say};
use crate::theme::{Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{
    Button, Glyph, Line, Look, SMALL_HEIGHT, SOON, announce, clip_node, focus_ring, rule_across, scroll_edge,
    scroll_style,
};
use eframe::egui::emath::GuiRounding as _;
use eframe::egui::{
    self, Color32, ColorImage, Context, Popup, Rect, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Theme, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};
use kyf_app::exporting::mask::{Hidden, Left, Sort};
use kyf_app::exporting::{
    self, Backdrop, Done, Format, LEAST_ZOOM, Made, Making, Order, Secrecy, Shot, Sight, Subject, Unmade,
    Unwritten, Wish, Writer, sheets,
};
use kyf_app::exporting::{Writing, texts};
use kyf_app::file_texts::Button as Pressed;
use kyf_app::model::VlanId;
use kyf_app::session::Insets;
use std::collections::HashSet;
use std::path::PathBuf;

mod choice;
mod fold;
mod grid;
mod paper;

/// Sous cette largeur de fenêtre, elle prend toute la place, sur une colonne.
const NARROW: f32 = 560.0;
/// À partir de celle-ci, elle est plus large.
const WIDE: f32 = 920.0;
/// Sa hauteur, au plus. Elle ne suit pas ce qu'elle contient : la fenêtre bougerait sous la souris.
const HEIGHT: f32 = 720.0;
/// Largeur, au plus, puis celle de la colonne des formats, puis l'écart entre les deux.
const SIZE: [(f32, f32, f32); 2] = [(660.0, 250.0, 18.0), (866.0, 330.0, 22.0)];
/// Ce qu'elle laisse au-dessus et en dessous d'elle.
const AROUND: f32 = 22.0;
/// Hauteur de l'aperçu, au plus. Il cède la place qu'il faut pour que rien ne défile, jusqu'à la deuxième. La dernière sert quand la
/// partie droite défile de toute façon.
const PREVIEW: f32 = 188.0;
const LEAST_PREVIEW: f32 = 80.0;
const SHORT_PREVIEW: f32 = 148.0;
/// Celle d'une feuille, selon la largeur de la fenêtre : la grande, la moyenne, puis celle qui prend toute la place. En dessous de la
/// dernière, on n'y reconnaît plus rien : la partie droite défile plutôt.
const SHEET: [f32; 3] = [316.0, 200.0, 226.0];
const LEAST_SHEET: f32 = 150.0;
/// Celle d'un tableau.
const TABLE: f32 = 156.0;
/// Le temps que l'on laisse à qui écrit dans un champ avant de tout refaire, en secondes.
const TYPED: f64 = 0.3;
/// Écart au-dessus de la phrase sur ce qui n'est pas masqué.
const STAYS: f32 = 8.0;
/// Retrait d'un avis après son triangle, puis d'une ligne après son point.
const WARNED: f32 = 26.0;
const DOTTED: f32 = 14.0;
/// La marge d'un petit bouton sans tour : son texte s'aligne sur les lignes.
const BUTTON: f32 = 10.0;
/// La part de la hauteur que prend l'avis, sa liste ouverte.
const UNFOLDED: f32 = 0.65;
/// Une ligne à masquer.
const ROW: f32 = 32.0;
/// Une préparation plus longue que cela se dit, en secondes.
const SLOW: f64 = 0.3;
/// De combien une flèche fait glisser l'aperçu.
const SLIDE: f32 = 40.0;
/// Le côté d'une case du damier, derrière une image sans fond.
const TILE: f32 = 8.0;
/// Place d'une barre de défilement, dans la marge : ce qui défile garde sa largeur, qu'elle soit là ou non.
const BAR: f32 = 12.0;
/// La question après un refus.
const ASKED: f32 = 456.0;

/// Ce qui est à l'écran.
enum Step {
    Choosing,
    /// Rien n'est écrit : pourquoi, et quoi faire.
    Refused(Box<Order>, Unwritten),
}

/// Ce que l'écran demande à la fenêtre.
pub enum Answer {
    /// Demander à Windows où l'écrire, sous ce nom.
    Place(String, Format),
    /// L'écrire après un oui : les schémas ouverts ont pu changer depuis la question.
    Again(Box<Order>),
}

/// Ce que l'écriture a donné.
pub enum Told {
    /// Écrit là. Pour des feuilles, ce qui se retient d'une fois sur l'autre.
    Written(PathBuf, Done, Option<sheets::Sheets>),
    /// Pas écrit, et l'écran n'est plus là pour le dire.
    Lost(PathBuf),
}

/// Où en est ce qui défile à droite. Cocher « Masquer » change ce qui est au-dessus de la case : elle, elle ne bouge pas.
#[derive(Default)]
struct Place {
    /// De combien c'est descendu.
    scrolled: f32,
    /// Le défilement à prendre à la prochaine image.
    goes: Option<f32>,
    /// La hauteur de l'aperçu, et la place pour laquelle elle a été choisie.
    preview: Option<(f32, egui::Vec2)>,
    /// Un vide sous l'avis, quand il n'y a plus assez à faire défiler.
    blank: f32,
    /// La hauteur de chaque case, depuis le haut de la partie droite.
    rows: [f32; 3],
    /// La case que l'on vient de cocher.
    ticked: Option<usize>,
    /// Cette case doit rester à cette hauteur.
    held: Option<(usize, f32)>,
    /// L'avis montre toute sa liste.
    is_unfolded: bool,
    /// De combien cette liste est descendue.
    listed: f32,
    /// Jusqu'où elle peut descendre.
    lowest: f32,
    /// La hauteur de la phrase sur ce qui reste lisible : en bas, toujours en vue, si une case est cochée ; sinon un vide après la
    /// dernière case, qui défile avec elle. La cocher ne pousse donc rien.
    foot: f32,
    /// L'avertissement du format montre tout.
    fold: fold::Fold,
    /// La liste vient de s'ouvrir : le clavier y va. Ou de se refermer : il revient au bouton.
    calls: bool,
}

/// L'image qui sortira, telle que l'aperçu la montre.
struct Picture {
    texture: TextureHandle,
    /// Pixels de la texture pour un du plan à 100 %.
    density: f32,
    /// La taille du plan à 100 %.
    plan: egui::Vec2,
    /// La couleur derrière elle. `None` : on voit au travers.
    ground: Option<kyf_scene::theme::Theme>,
    /// De combien on l'a fait glisser.
    slid: egui::Vec2,
}

impl Picture {
    fn new(ctx: &Context, shot: &Shot) -> Self {
        let (width, height) = shot.pixels.size;
        let size = [width as usize, height as usize];
        let image = ColorImage::from_rgba_premultiplied(size, &shot.pixels.values);
        let plan = vec2(shot.plan.0 as f32, shot.plan.1 as f32);
        Self {
            texture: ctx.load_texture("image à exporter", image, TextureOptions::LINEAR),
            density: width as f32 / plan.x,
            plan,
            ground: shot.ground,
            slid: egui::Vec2::ZERO,
        }
    }

    /// Sa taille dans cette place : tout le plan si ses noms s'y lisent encore, et jamais plus fine que le fichier.
    fn fit(&self, ctx: &Context, room: egui::Vec2) -> egui::Vec2 {
        let own = self.density / ctx.pixels_per_point();
        let zoom = (room / self.plan).min_elem().clamp(LEAST_ZOOM as f32, 1.0);
        // À un cheveu près, ses propres pixels : plus nets qu'une image à peine étirée.
        let zoom = if zoom > own * 0.98 { own } else { zoom };
        self.plan * zoom
    }

    /// La pose à cette taille. Elle ne quitte pas les bords de sa place.
    fn paint(&mut self, ui: &Ui, rect: Rect, size: egui::Vec2, by: egui::Vec2) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let light = Palette::of(Theme::Light);
        match self.ground {
            Some(theme) => {
                let plan = crate::theme::color(theme, kyf_scene::Token::Plan);
                painter.rect_filled(rect, 0, plan);
            }
            None => {
                painter.rect_filled(rect, 0, light.field);
                let count = (rect.size() / TILE).ceil();
                for (x, y) in (0..count.y as u32).flat_map(|y| (0..count.x as u32).map(move |x| (x, y))) {
                    if (x + y) % 2 == 0 {
                        let from = rect.min + vec2(x as f32, y as f32) * TILE;
                        painter.rect_filled(Rect::from_min_size(from, vec2(TILE, TILE)), 0, light.active);
                    }
                }
            }
        }
        let (start, at) = lay(rect.size(), size, self.slid + by);
        self.slid = at - start;
        let dense = ui.ctx().pixels_per_point();
        let corner = ((rect.min + at).to_vec2() * dense).round() / dense;
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(
            self.texture.id(),
            Rect::from_min_size(corner.to_pos2(), size),
            whole,
            Color32::WHITE,
        );
    }
}

/// Où commence une image de cette taille dans cette place, puis où elle est une fois glissée d'autant. Plus grande que sa place, elle
/// commence en haut, au milieu, et n'en quitte pas les bords ; sinon, elle est au centre.
fn lay(room: egui::Vec2, size: egui::Vec2, slid: egui::Vec2) -> (egui::Vec2, egui::Vec2) {
    let gap = room - size;
    let start = vec2(gap.x / 2.0, gap.y.max(0.0) / 2.0);
    let kept = |gap: f32, start: f32, slid: f32| {
        if gap < 0.0 {
            (start + slid).clamp(gap, 0.0)
        } else {
            start
        }
    };
    (
        start,
        vec2(kept(gap.x, start.x, slid.x), kept(gap.y, start.y, slid.y)),
    )
}

/// L'export en cours.
pub struct Exporting {
    writer: Writer,
    step: Option<Step>,
    subject: Option<(Subject, Secrecy)>,
    /// Les choix. Ils restent d'un export à l'autre, tant que kyfTopo est ouvert.
    wish: Wish,
    /// Ce que l'on a dit des numéros. `None` : ils suivent les noms et les adresses.
    numbers: Option<bool>,
    /// Ce que les réglages masquent d'office : chaque export recommence au moins par là.
    usual: Hidden,
    /// Comment le dernier PDF s'est imprimé.
    printed: sheets::Sheets,
    /// Le jour, tel que le cartouche l'écrit.
    today: String,
    /// Les pages du schéma.
    pages: Vec<sheets::PageLine>,
    /// Depuis quand on écrit dans un champ : on attend la fin du mot pour tout refaire.
    typed: f64,
    making: Option<Making>,
    /// Depuis quand elle se prépare.
    since: f64,
    made: Option<Result<Made, Unmade>>,
    /// Celle du même export, si c'en est une.
    picture: Option<Picture>,
    /// La feuille que l'on regarde.
    paper: paper::Turned,
    /// Le tableau que l'on regarde.
    grid: Option<grid::Grid>,
    writing: Option<(Writing, Done, Option<sheets::Sheets>)>,
    place: Place,
    /// Une étape de plus à chaque fois : le clavier y va alors.
    number: u64,
    /// La liste des formats était ouverte à la dernière image.
    has_list: bool,
    viewer: Viewer,
    /// Les dessins d'où viennent des schémas, depuis le lancement.
    imported: Vec<PathBuf>,
}

impl Default for Exporting {
    fn default() -> Self {
        Self {
            // Le vrai lancement donne le sien. Celui-ci ne remplace aucun fichier : il ne saurait pas où garder l'ancien.
            writer: exporting::writer(None),
            step: None,
            subject: None,
            wish: Wish::new(Format::Kyftopo, Hidden::default()),
            numbers: None,
            usual: Hidden::default(),
            printed: sheets::Sheets::default(),
            today: String::new(),
            pages: Vec::new(),
            typed: f64::NEG_INFINITY,
            making: None,
            since: 0.0,
            made: None,
            picture: None,
            paper: paper::Turned::default(),
            grid: None,
            writing: None,
            place: Place::default(),
            number: 0,
            has_list: false,
            viewer: Viewer::in_theme(Theme::Light),
            imported: Vec::new(),
        }
    }
}

impl Exporting {
    /// Écrit autrement que sur le disque du poste, pour les essais.
    pub fn set_writer(&mut self, writer: Writer) {
        self.writer = writer;
    }

    /// Ce qui se masque d'office, selon les réglages. Le prochain export commence ainsi.
    pub fn hide_by_default(&mut self, hidden: Hidden) {
        if self.usual != hidden {
            (self.usual, self.wish.hidden) = (hidden, hidden);
            self.follow();
        }
    }

    /// Les numéros suivent les noms et les adresses, tant que l'on n'en a rien dit.
    fn follow(&mut self) {
        self.wish.hides_numbers = self.numbers.unwrap_or(self.wish.hidden.any());
    }

    /// Comment le dernier PDF s'est imprimé, selon les réglages. Le prochain commence ainsi.
    pub fn print_by_default(&mut self, sheets: &sheets::Sheets) {
        if self.printed != *sheets {
            self.printed = sheets.clone();
            self.wish.sheets = sheets.clone();
        }
    }

    /// Le jour qu'il est, pour le cartouche. À dire avant de commencer.
    pub fn set_day(&mut self, today: String) {
        self.today = today;
    }

    /// « Exporter… », pour ce schéma tel qu'il est maintenant. `following` : le VLAN que l'on y suit.
    pub fn begin(&mut self, subject: Subject, secrecy: Secrecy, following: Option<VlanId>) {
        if self.step.is_some() || self.writing.is_some() {
            return;
        }
        self.pages = sheets::pages(&subject);
        // Ni les pages, ni le titre ne valent pour un autre schéma.
        self.wish.sheets = sheets::Sheets {
            title: one_line(&subject.name),
            date: self.today.clone(),
            ..self.wish.sheets.kept()
        };
        self.subject = Some((subject, secrecy));
        self.wish.hidden.names |= self.usual.names;
        self.wish.hidden.addresses |= self.usual.addresses;
        // Décochés, c'était pour cette fois.
        self.numbers.take_if(|hides| !*hides);
        self.follow();
        self.forget();
        self.place = Place::default();
        self.wish.following = following;
        self.put(Step::Choosing);
    }

    /// Un schéma vient de ce dessin : l'export ne l'écrasera pas.
    pub fn spare(&mut self, path: PathBuf) {
        self.imported.push(path);
    }

    /// Vrai si quelque chose est à l'écran.
    pub fn is_open(&self) -> bool {
        self.step.is_some()
    }

    /// Quelle étape est à l'écran.
    pub fn number(&self) -> u64 {
        self.number
    }

    /// Vrai si l'étape à l'écran demande de remplacer un fichier, ou d'écrire sans protection.
    pub fn discards(&self) -> bool {
        matches!(
            self.step,
            Some(Step::Refused(_, Unwritten::Exists | Unwritten::Unprotected))
        )
    }

    fn put(&mut self, step: Step) {
        (self.step, self.has_list) = (Some(step), false);
        self.number += 1;
    }

    fn close(&mut self) {
        (self.step, self.subject) = (None, None);
        // L'image qui se dessinait s'arrête là.
        self.forget();
    }

    /// Lâche ce qui était prêt, et ce qui se préparait.
    fn forget(&mut self) {
        (self.making, self.made, self.picture) = (None, None, None);
        (self.paper, self.grid) = (paper::Turned::default(), None);
        self.typed = f64::NEG_INFINITY;
    }

    /// Windows a dit où. `open` : les fichiers des schémas ouverts.
    pub fn place(&mut self, ctx: &Context, path: &std::path::Path, open: Vec<PathBuf>) {
        let (Some((subject, secrecy)), Some(Ok(made))) = (&self.subject, &self.made) else {
            return;
        };
        if self.writing.is_some() || made.wish != self.asked() {
            return;
        }
        // Si l'extension manquait, Windows a parlé d'un autre fichier : la question se repose ici.
        let (path, is_added) = made.wish.format.complete(path);
        let order = Order {
            path,
            bytes: made.bytes.clone(),
            version: subject.saving.version(),
            open,
            imported: self.imported.clone(),
            replaces: !is_added,
            is_always_new: made.wish.format.is_always_new(),
            secrecy: *secrecy,
            in_clear: false,
        };
        self.write(ctx, order);
    }

    /// La même écriture, après un oui.
    pub fn again(&mut self, ctx: &Context, mut order: Order, open: Vec<PathBuf>) {
        if self.writing.is_none() {
            (order.open, order.imported) = (open, self.imported.clone());
            self.write(ctx, order);
        }
    }

    fn write(&mut self, ctx: &Context, order: Order) {
        let wake = ctx.clone();
        let writer = Writer::clone(&self.writer);
        let writing = Writing::start(order, writer, move || wake.request_repaint());
        let made = self.made.as_ref().and_then(|made| made.as_ref().ok());
        let left = [Sort::Name, Sort::Address, Sort::Number].map(|sort| {
            let left = made.iter().flat_map(|made| &made.left);
            left.filter(|left| left.sort == sort).count()
        });
        let wish = self.asked();
        let album = made.and_then(|made| made.album.as_ref());
        let done = Done {
            hidden: wish.hidden,
            // Sans numéro dans ce schéma, rien n'a été masqué.
            hides_numbers: wish.hides_numbers && made.is_some_and(|made| made.numbers > 0),
            left,
            sheets: album.map_or(0, |album| album.count()),
        };
        self.writing = Some((writing, done, album.map(|_| wish.sheets.kept())));
        ctx.request_repaint();
    }

    /// Ce qui est demandé. Le fond n'est qu'à une image, les pages qu'à un PDF et à un dessin, et le VLAN suivi qu'à une image et à un PDF : les changer ne refait pas les autres formats.
    fn asked(&self) -> Wish {
        let own = &self.wish;
        let mut asked = Wish::new(own.format, own.hidden);
        if own.format.is_picture() {
            asked.backdrop = own.backdrop;
        }
        if own.format == Format::Pdf {
            asked.sheets = own.sheets.clone();
        } else if own.format.has_pages() {
            asked.sheets.apart = own.sheets.apart.clone();
        }
        if own.format.is_picture() || own.format == Format::Pdf {
            asked.following = own.following;
        }
        // Les autres n'ont pas ce champ, donc pas de case : un numéro cité dans un texte y suit les noms et les adresses.
        if matches!(own.format, Format::Kyftopo | Format::KyfRev | Format::Csv) {
            asked.hides_numbers = own.hides_numbers;
        }
        if own.format == Format::Csv {
            asked.listing = own.listing;
        }
        asked
    }

    /// Avance ce qui se prépare et ce qui s'écrit. À appeler à chaque image.
    pub fn tick(&mut self, ctx: &Context) -> Option<Told> {
        if let Backdrop::Screen(theme) = &mut self.wish.backdrop {
            *theme = Palette::now(ctx).scene;
        }
        // On en est revenu : arrivé après, il prendrait la place de ce qui est prêt.
        let asked = self.asked();
        self.making.take_if(|making| making.wish() != &asked);
        if let Some(mut answer) = self.making.as_ref().and_then(Making::answer) {
            self.making = None;
            let format = |made: &Result<Made, Unmade>| made.as_ref().ok().map(|made| made.wish.format);
            let is_same = self
                .made
                .as_ref()
                .is_some_and(|made| format(made) == format(&answer));
            if is_same {
                let ticked = self.place.ticked.take();
                self.place.held = ticked.map(|rank| (rank, self.place.rows[rank]));
                self.place.is_unfolded = false;
            } else {
                // Un autre format se lit du début.
                self.place = Place {
                    goes: Some(0.0),
                    ..Place::default()
                };
            }
            let shot = answer.as_mut().ok().and_then(|made| made.shot.take());
            let own = answer.as_ref().ok();
            let album = own.and_then(|made| made.album.as_deref());
            let first = self.subject.as_ref().map_or(0, |(subject, _)| {
                let apart = &self.wish.sheets.apart;
                let before = 0..subject.saving.page();
                before.filter(|page| !apart.contains(page)).count()
            });
            let is_noticed = self.paper.arrives(album, is_same, first);
            if is_noticed && is_same {
                // L'aperçu cède sa place à l'avis, ou la reprend.
                self.place.preview = None;
            }
            let table = own.and_then(|made| made.table.clone());
            self.grid = table.map(|table| grid::Grid::new(table, self.grid.take().filter(|_| is_same)));
            // L'ancienne feuille reste jusqu'à ce que la nouvelle soit dessinée.
            let has_sheets = own.is_some_and(|made| made.album.is_some());
            let before = self.picture.take().filter(|_| is_same);
            if has_sheets {
                self.picture = before;
            } else {
                let slid = before.map(|own| own.slid);
                self.picture = shot.map(|shot| Picture {
                    slid: slid.unwrap_or_default(),
                    ..Picture::new(ctx, &shot)
                });
            }
            self.made = Some(answer);
            ctx.request_repaint();
        }
        if let Some(shot) = self.paper.answer() {
            // Sans elle, celle d'avant s'en va : elle montrerait autre chose que ce que l'on demande.
            self.picture = shot.map(|shot| Picture::new(ctx, &shot));
            ctx.request_repaint();
        }
        let waited = ctx.input(|input| input.time) - self.typed;
        if waited < TYPED {
            ctx.request_repaint_after_secs((TYPED - waited) as f32 + 0.01);
        }
        let made = self.made.as_ref();
        let has_it = made.is_some_and(|made| made.as_ref().map_or(true, |made| made.wish == asked));
        if let Some((subject, _)) = &self.subject
            && !has_it
            && self.making.is_none()
            && waited >= TYPED
        {
            let wake = ctx.clone();
            let own = subject.clone();
            self.since = ctx.input(|input| input.time);
            ctx.request_repaint_after_secs(SLOW as f32 + 0.05);
            self.making = Some(Making::start(own, asked, sight(ctx), move || {
                wake.request_repaint()
            }));
        }
        let answer = self.writing.as_ref().and_then(|(writing, ..)| writing.answer())?;
        let (writing, done, kept) = self.writing.take()?;
        ctx.request_repaint();
        let order = writing.order();
        match answer {
            Ok(()) => {
                let path = order.path.clone();
                self.close();
                Some(Told::Written(path, done, kept))
            }
            Err(_) if self.step.is_none() => Some(Told::Lost(order.path.clone())),
            Err(why) => {
                self.put(Step::Refused(Box::new(order.clone()), why));
                None
            }
        }
    }

    fn wants(&mut self, wish: Wish) {
        if self.wish.format != wish.format {
            // Un refus ne vaut que pour son format.
            self.made.take_if(|made| made.is_err());
        }
        self.wish = wish;
    }

    /// Le nom à proposer, si l'export demandé est prêt.
    fn ready(&self) -> Option<String> {
        let made = self.made.as_ref()?.as_ref().ok()?;
        let is_ready = made.wish == self.asked() && self.writing.is_none();
        is_ready.then(|| format!("{}.{}", made.name, made.wish.format.extension()))
    }

    /// Montre l'étape.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, is_new: bool) -> Option<Answer> {
        if let Some(Step::Refused(order, why)) = &self.step {
            let asked = texts::unwritten(&order.path, why);
            let (pressed, escaped) = asking::window(ui, palette, &asked.title, ASKED, |ui| {
                heading(ui, palette, &asked.title, Some(palette.warning));
                asking::write(ui, &asked.text, palette.ink);
                ui.add_space(2.0);
                asking::answers(ui, palette, &asked, is_new)
            });
            let pressed = pressed.or(escaped.then_some(Pressed::Cancel))?;
            let mut order = (**order).clone();
            self.put(Step::Choosing);
            ui.ctx().request_repaint();
            match pressed {
                Pressed::Replace => order.replaces = true,
                // Les deux questions sont distinctes : l'autre se repose s'il le faut.
                Pressed::InClear => order.in_clear = true,
                Pressed::Retry => {}
                Pressed::SaveAs(_) => return self.answer(),
                _ => return None,
            }
            return Some(Answer::Again(Box::new(order)));
        }
        self.step.as_ref()?;
        let (pressed, escaped) = self.choose(ui, palette, is_new);
        if escaped || pressed == Some(false) {
            // Ce qui s'écrit finit de s'écrire, et se dira.
            self.close();
            return None;
        }
        pressed.and_then(|_| self.answer())
    }

    fn answer(&self) -> Option<Answer> {
        self.ready().map(|name| Answer::Place(name, self.wish.format))
    }

    /// Vrai pour « Choisir le dossier… », faux pour « Annuler ». Puis vrai si l'on y renonce autrement.
    fn choose(&mut self, ui: &Ui, palette: &Palette, is_new: bool) -> (Option<bool>, bool) {
        let screen = asking::room(ui.ctx());
        let (is_narrow, sizes) = sizes(screen.width());
        let height = if is_narrow {
            screen.height()
        } else {
            (screen.height() - 2.0 * AROUND).min(HEIGHT)
        };
        let size = asking::Size {
            width: sizes.0 - 2.0 * asking::MARGIN,
            is_whole: is_narrow,
            stays: true,
        };
        asking::window_of(ui, palette, texts::TITLE, size, |ui| {
            let top = ui.next_widget_position().y;
            heading(ui, palette, texts::TITLE, None);
            ui.add_space(-6.0);
            let name = self
                .subject
                .as_ref()
                .map(|(subject, _)| texts::subject(&subject.name));
            say(ui, &name.unwrap_or_default(), regular(SMALL), palette.second);
            let title = ui.next_widget_position().y - top;
            // Les boutons, le trait, et ce qui les écarte.
            let foot = SMALL_HEIGHT + 31.0;
            let room = (height - 2.0 * asking::MARGIN - 2.0 - title - foot).max(80.0);
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), room), Sense::hover());
            ui.scope(|ui| {
                scroll_style(ui, palette, 6.0);
                let beside = if is_narrow { 0.0 } else { sizes.1 + sizes.2 };
                if !is_narrow {
                    let place = Rect::from_min_size(area.min, vec2(sizes.1, room));
                    column(ui, palette, "formats", place, None, |ui| {
                        self.formats(ui, palette, is_new);
                    });
                }
                let place = area.with_min_x(area.left() + beside);
                self.beside(ui, palette, place, |this, ui| {
                    if is_narrow {
                        this.format_list(ui, palette, is_new);
                    }
                });
            });
            let left = self.made.as_ref().and_then(|made| made.as_ref().ok());
            let left = left.map_or(&[][..], |made| &made.left);
            announce(ui, "noms qui restent", area.min, &texts::left_aloud(left));
            rule_across(ui, palette);
            let row = Rect::from_min_size(
                ui.next_widget_position(),
                vec2(ui.available_width(), SMALL_HEIGHT),
            );
            let can_go = self.ready().is_some();
            let cancel = Button::text(texts::CANCEL, Look::Framed).small();
            let go = Button::text(texts::CHOOSE, Look::Primary).small().enabled(can_go);
            let all = at_right(ui, palette, vec![cancel, go]);
            let is_writing = self.writing.is_some();
            let is_slow = self.making.is_some() && ui.input(|input| input.time) - self.since > SLOW;
            let said = match (is_writing, is_slow) {
                (true, _) => texts::WRITING,
                (false, true) => texts::PREPARING,
                (false, false) => "",
            };
            announce(ui, "écriture de l'export", row.min, said);
            if !said.is_empty() {
                let text = ui
                    .painter()
                    .layout_no_wrap(said.to_owned(), regular(SMALL), palette.second);
                let at = pos2(row.left(), row.center().y - text.size().y / 2.0);
                ui.painter().galley(at, text, palette.second);
            }
            match all.iter().position(Response::clicked) {
                Some(0) => Some(false),
                Some(_) if can_go => Some(true),
                _ => None,
            }
        })
    }

    /// La place que laisse, au-dessus d'elle, la phrase sur ce qui n'est pas masqué : voir [`Self::stays`]. Puis le vide à laisser après
    /// la dernière case, tant que la phrase n'est pas là.
    fn above_stays(&mut self, ui: &Ui, place: Rect) -> (Rect, f32) {
        let Some(Ok(made)) = &self.made else {
            return (place, 0.0);
        };
        let hides = made.wish.hides();
        if !hides && made.addresses + made.names + made.numbers == 0 {
            return (place, 0.0);
        }
        let height = lines(ui, &made.stays, place.width());
        self.place.foot = self.place.foot.max(height + STAYS);
        if hides {
            (place.with_max_y(place.bottom() - self.place.foot), 0.0)
        } else {
            (place, self.place.foot)
        }
    }

    /// Dès qu'une case est cochée, ce qui n'est pas masqué : juste sous les cases, et toujours en vue. `above` : la place au-dessus.
    fn stays(&self, ui: &mut Ui, palette: &Palette, above: Rect) {
        let Some(Ok(made)) = &self.made else { return };
        if !made.wish.hides() {
            return;
        }
        let rows = above.top() + self.place.rows.iter().fold(0.0_f32, |one, other| one.max(*other)) + ROW;
        let from = pos2(above.left(), rows.clamp(above.top(), above.bottom()) + STAYS);
        let under = Rect::from_min_size(from, vec2(above.width(), self.place.foot));
        let mut own = ui.new_child(egui::UiBuilder::new().max_rect(under));
        let short = made.stays.clone();
        let galley = own
            .painter()
            .layout(short, regular(SMALL), palette.ink, under.width());
        let (place, node) = own.allocate_exact_size(galley.size(), Sense::hover());
        // Courte à l'écran ; entière au survol et pour le lecteur d'écran.
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &made.stays_whole));
        own.painter().galley(place.min, galley, palette.ink);
        if made.stays != made.stays_whole {
            // Jamais plus large que la phrase courte : à 470, elle sortirait de la fenêtre.
            node.on_hover_ui(|ui| {
                ui.set_max_width(under.width().min(ui.spacing().tooltip_width));
                ui.label(&made.stays_whole);
            });
        }
    }

    /// L'avis sur les noms qui restent, toujours en vue, puis le reste, qui défile dessous. `before` : ce qui vient avant le reste.
    fn beside(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        place: Rect,
        before: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let whole = place.size();
        let (place, spare) = self.above_stays(ui, place);
        let mut notice = 0.0;
        if let Some(Ok(made)) = &self.made
            && !made.left.is_empty()
        {
            let mut top = ui.new_child(egui::UiBuilder::new().max_rect(place));
            warned(&mut top, palette, &made.left, place.height(), &mut self.place);
            notice = top.min_rect().height() + 10.0;
        }
        let start = notice + self.place.blank;
        let under = place.with_min_y((place.top() + start).min(place.bottom() - ROW));
        let goes = self.place.goes.take();
        let scrolled = goes.unwrap_or(self.place.scrolled);
        let (most, least, short) = self.heights(ui, whole.x);
        self.place.scrolled = column(ui, palette, "valeurs", under, goes, |ui| {
            before(self, ui);
            self.view(ui, palette);
            let preview = self.place.preview.map_or(most, |(height, _)| height);
            if self.shows(Format::Pdf) {
                self.sheets(ui, palette, preview);
            } else {
                // Ce que l'on choisit passe avant ce qui en découle.
                self.drawn_pages(ui, palette);
                self.listing(ui, palette);
                self.changes(ui, palette);
                if self.shows(Format::Csv) {
                    self.table(ui, palette, preview);
                } else {
                    self.preview(ui, palette, preview);
                }
                self.backdrop(ui, palette);
            }
            self.values(ui, palette, place.top(), spare);
            let is_made = matches!(self.made, Some(Ok(_)));
            if is_made && self.place.preview.is_none_or(|(_, own)| own != whole) {
                let room = under.height() - (ui.min_rect().height() - preview);
                let height = if room < least { short } else { room.min(most) };
                self.place.preview = Some((height, whole));
                ui.ctx().request_discard("l'aperçu prend la place qui reste");
                ui.ctx().request_repaint();
            }
            let mut lowest = scrolled;
            if let Some((rank, wanted)) = self.place.held.take() {
                // Où elle serait sans défiler ni vide, puis ce qu'il manque.
                let natural = self.place.rows[rank] + scrolled - self.place.blank;
                // Une ligne de plus en bas ne doit pas la couvrir.
                let mut more = natural - wanted.min(place.height() - ROW).max(notice);
                // L'aperçu cède ce qu'il faut plutôt que de faire défiler, et le reprend ensuite.
                if scrolled <= 0.0 && more <= preview - least || more < 0.0 {
                    let height = (preview - more).min(most);
                    more -= preview - height;
                    self.place.preview = Some((height, whole));
                }
                (self.place.goes, self.place.blank) = (Some(more.max(0.0)), (-more).max(0.0));
                lowest = lowest.max(more);
                ui.ctx().request_discard("la case cochée garde sa place");
                ui.ctx().request_repaint();
            }
            // Le bas reste vide tant qu'il le faut pour ne pas remonter tout seul. egui retient jusqu'où l'on peut défiler : la place se
            // fait donc avant d'y aller.
            let missing = lowest + under.height() - ui.min_rect().height();
            if lowest > 0.0 && missing > 0.0 {
                ui.spacing_mut().item_spacing.y = 0.0;
                // `add_space` n'agrandirait pas ce qui défile.
                ui.allocate_exact_size(vec2(1.0, missing), Sense::hover());
            }
        });
        self.stays(ui, palette, place);
    }

    /// Vrai si ce qui est prêt est dans ce format.
    fn shows(&self, format: Format) -> bool {
        matches!(&self.made, Some(Ok(made)) if made.wish.format == format)
    }

    /// La hauteur de l'aperçu : au plus, au moins sans défiler, puis celle qu'il prend quand il faut défiler. `width` : sa largeur.
    fn heights(&self, ui: &Ui, width: f32) -> (f32, f32, f32) {
        if self.shows(Format::Csv) {
            return (TABLE, LEAST_PREVIEW, TABLE);
        }
        if !self.shows(Format::Pdf) {
            return (PREVIEW, LEAST_PREVIEW, SHORT_PREVIEW);
        }
        let most = if asking::room(ui.ctx()).width() < NARROW {
            SHEET[2]
        } else {
            SHEET[usize::from(width < paper::ABREAST)]
        };
        (most, LEAST_SHEET, most)
    }

    /// Les formats, l'un sous l'autre. Haut et bas passent de l'un à l'autre.
    fn formats(&mut self, ui: &mut Ui, palette: &Palette, is_new: bool) {
        title(ui, palette, texts::FORMAT, "");
        let mut picked = None;
        let is_short = ui.available_width() < SIZE[1].1;
        for (name, help, format) in texts::FORMATS {
            let is_on = format == self.wish.format;
            let short = texts::short(format).filter(|_| is_short);
            let card = card(ui, palette, (name, help, short.unwrap_or(help)), is_on);
            if !is_on {
                if card.clicked() {
                    picked = Some(format);
                }
                continue;
            }
            if is_new {
                card.request_focus();
            }
            if card.has_focus() {
                let arrows = egui::EventFilter {
                    vertical_arrows: true,
                    ..egui::EventFilter::default()
                };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(card.id, arrows));
                let count =
                    |key| ui.input_mut(|input| input.count_and_consume_key(egui::Modifiers::NONE, key));
                let (up, down) = (count(egui::Key::ArrowUp), count(egui::Key::ArrowDown));
                let all: Vec<Format> = texts::FORMATS.iter().map(|(.., format)| *format).collect();
                let at = all.iter().position(|one| *one == self.wish.format).unwrap_or(0);
                // Sans flèche, ne rien dire : un clic venu du lecteur d'écran laisse le clavier ici, et il compte.
                if up + down > 0 {
                    picked = all
                        .get((at + down).saturating_sub(up).min(all.len() - 1))
                        .copied();
                }
            }
        }
        if let Some(format) = picked.filter(|format| *format != self.wish.format) {
            self.wants(Wish {
                format,
                ..self.wish.clone()
            });
            // Le clavier suit le format choisi.
            self.number += 1;
            ui.ctx().request_repaint();
        }
    }

    /// Les mêmes, dans une liste.
    fn format_list(&mut self, ui: &mut Ui, palette: &Palette, is_new: bool) {
        title(ui, palette, texts::FORMAT, "");
        let now = texts::FORMATS
            .iter()
            .find(|(.., format)| *format == self.wish.format);
        let (name, help) = now.map_or(("", ""), |(name, help, _)| (*name, *help));
        let spoken = format!("{}\u{a0}: {name}. {help}", texts::FORMAT);
        let width = ui.available_width();
        let button = Button::text(&spoken, Look::Framed).shows(name).opens_list();
        let button = button.width(width).show(ui, palette);
        clip_node(ui, &button);
        into_view(&button);
        if is_new {
            button.request_focus();
        }
        say(ui, help, regular(SMALL), palette.second);
        let mut picked = None;
        let shown = Popup::menu(&button)
            .accessible_name(texts::FORMAT)
            .gap(3.0)
            .frame(crate::bar::menu_frame(palette))
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (name, _, format) in texts::FORMATS {
                    let is_on = format == self.wish.format;
                    let line = Line::new(Role::MenuItemRadio, name, width - 12.0).on(is_on);
                    let line = line.show(ui, palette);
                    if !self.has_list && is_on {
                        line.request_focus();
                    }
                    if line.clicked() {
                        picked = Some(format);
                    }
                }
            });
        if let Some(shown) = shown {
            own_list(ui.ctx(), shown.response.layer_id);
        }
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button));
        // Choisie ou refermée au clavier, la liste le rend à son bouton.
        if std::mem::replace(&mut self.has_list, is_open) && !is_open {
            button.request_focus();
        }
        if let Some(format) = picked {
            self.wants(Wish {
                format,
                ..self.wish.clone()
            });
            ui.ctx().request_repaint();
        }
    }

    /// Une image et un PDF suivent le VLAN que suit le plan : la fenêtre le dit, et peut tout montrer. Le plan, lui, garde sa vue.
    fn view(&mut self, ui: &mut Ui, palette: &Palette) {
        let Some(vlan) = self.asked().following else {
            return;
        };
        let mut clicked = false;
        framed_with(ui, palette, &texts::following(vlan), false, |ui| {
            let whole = Button::text(texts::WHOLE, Look::Framed).small().show(ui, palette);
            clip_node(ui, &whole);
            into_view(&whole);
            clicked = whole.clicked();
        });
        ui.add_space(6.0);
        if clicked {
            self.wants(Wish {
                following: None,
                ..self.wish.clone()
            });
            // Le bouton s'en va : le clavier retourne au format.
            self.number += 1;
            ui.ctx().request_repaint();
        }
    }

    /// Ce qui change dans ce format, ou pourquoi il ne se fait pas.
    fn changes(&mut self, ui: &mut Ui, palette: &Palette) {
        match &self.made {
            Some(Ok(made)) => {
                fold::told(ui, palette, made, made.warns, &mut self.place.fold);
            }
            Some(Err(why)) => framed(ui, palette, &texts::unmade(why), &[], true),
            // Rien ne bouge pendant la première préparation : elle ne dure qu'un instant.
            None => _ = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover()),
        }
        ui.add_space(6.0);
    }

    /// Le fond d'une image, puis ce qui viendra plus tard.
    fn backdrop(&mut self, ui: &mut Ui, palette: &Palette) {
        if !self
            .made
            .as_ref()
            .is_some_and(|made| made.as_ref().is_ok_and(|made| made.wish.format.is_picture()))
        {
            return;
        }
        let mut wish = self.wish.clone();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let mut own = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        own.spacing_mut().item_spacing.x = 0.0;
        let label = own.label(
            egui::RichText::new(texts::BACKDROP)
                .font(strong(TEXT))
                .color(palette.ink),
        );
        clip_node(&own, &label);
        own.add_space(12.0);
        for (name, backdrop) in [
            ("Clair", Backdrop::Light),
            ("Comme à l'écran", Backdrop::Screen(palette.scene)),
            ("Transparent", Backdrop::Clear),
        ] {
            let spoken = format!("{}\u{a0}: {name}", texts::BACKDROP);
            let is_on = std::mem::discriminant(&backdrop) == std::mem::discriminant(&wish.backdrop);
            let button = Button::text(&spoken, Look::Framed)
                .shows(name)
                .small()
                .held(is_on);
            let button = button.show(&mut own, palette);
            clip_node(&own, &button);
            into_view(&button);
            if button.clicked() {
                wish.backdrop = backdrop;
            }
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), SMALL_HEIGHT), Sense::hover());
        let mut left = row.left();
        for name in texts::LATER {
            left = later(ui, palette, name, pos2(left, row.center().y)) + 18.0;
        }
        ui.add_space(4.0);
        if wish != self.wish {
            self.wants(wish);
            ui.ctx().request_repaint();
        }
    }

    /// L'image du fichier. Elle glisse si elle est plus grande que sa place.
    fn shown(&mut self, ui: &mut Ui, palette: &Palette, height: f32) {
        let Some(picture) = &mut self.picture else { return };
        let room = vec2(ui.available_width(), height);
        let size = picture.fit(ui.ctx(), room);
        let is_part = size.x > room.x + 0.5 || size.y > room.y + 0.5;
        title(
            ui,
            palette,
            texts::PREVIEW,
            if is_part { texts::PART } else { "" },
        );
        let (rect, plan, by) = stage(ui, height, is_part);
        if ui.is_rect_visible(rect) {
            picture.paint(ui, rect, size, by);
        }
        edge(ui, palette, rect, &plan);
    }

    /// Le plan tel qu'il sortira. Il se déplace, et rien d'autre.
    fn preview(&mut self, ui: &mut Ui, palette: &Palette, height: f32) {
        if self.picture.is_some() {
            return self.shown(ui, palette, height);
        }
        let whole = ui.available_width();
        let mut made = self.made.as_mut().and_then(|made| made.as_mut().ok());
        let page = made.as_ref().and_then(|made| made.page);
        let mut is_part = false;
        if let Some(made) = &mut made {
            let session = &mut made.session;
            let wanted = kyf_scene::Point::new(whole.into(), height.into());
            if session.size() != wanted {
                let insets = Insets {
                    left: 12.0,
                    right: 12.0,
                    top: 12.0,
                    bottom: 12.0,
                };
                session.reframe(wanted.x, wanted.y, insets, false);
                session.fit(insets);
                let zoom = session.view().zoom;
                if zoom < LEAST_ZOOM {
                    // Le haut du plan, au milieu.
                    let anchor = kyf_scene::Point::new(wanted.x / 2.0, 12.0);
                    let whole = session.scene().on_screen(&session.view());
                    let top = whole.map_or(12.0, |all| all.min.y);
                    session.pan_by(0.0, 12.0 - top);
                    session.zoom_by(LEAST_ZOOM / zoom, anchor);
                }
            }
            let view = session.view();
            let all = session.scene().on_screen(&view);
            is_part = all.is_some_and(|all| all.width() > wanted.x || all.height() > wanted.y);
        }
        title(ui, palette, texts::PREVIEW, &texts::shown_page(page, is_part));
        let (rect, plan, by) = stage(ui, height, is_part);
        if ui.is_rect_visible(rect)
            && let Some(made) = made
        {
            if by != egui::Vec2::ZERO {
                made.session.pan_by(by.x.into(), by.y.into());
            }
            self.viewer.paint(ui, rect, &made.session, &HashSet::new(), None);
        }
        edge(ui, palette, rect, &plan);
    }

    /// Ce que le fichier montre, et ce qui s'y masque.
    /// `top` : le haut de la partie droite. `spare` : le vide à laisser dessous.
    fn values(&mut self, ui: &mut Ui, palette: &Palette, top: f32, spare: f32) {
        let Some(Ok(made)) = &self.made else { return };
        title(ui, palette, texts::shows(made.wish.format), "");
        let mut wish = self.wish.clone();
        let mut pressed = None;
        let rows = [
            (
                made.addresses,
                texts::addresses(made.addresses),
                &mut wish.hidden.addresses,
            ),
            (made.names, texts::names(made.names), &mut wish.hidden.names),
            (
                made.numbers,
                texts::numbers(made.numbers),
                &mut wish.hides_numbers,
            ),
        ];
        let mut is_empty = true;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (rank, (count, text, is_hidden)) in rows.into_iter().enumerate() {
                // Une case cochée reste en vue, même si ce schéma n'a rien à masquer.
                if count == 0 && !(*is_hidden && rank < 2) {
                    continue;
                }
                is_empty = false;
                let line = row(ui, palette, &text, *is_hidden);
                self.place.rows[rank] = line.rect.top() - top;
                // Une case que la souris touche se voit déjà, et une case tenue à sa place ne défile pas d'elle-même.
                let by_mouse = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
                if self.place.held.is_none() && !by_mouse && line.gained_focus() {
                    // Avec la place de la phrase : elle viendra dessous, sans la pousser.
                    ui.scroll_to_rect(line.rect.with_max_y(line.rect.bottom() + spare), None);
                }
                if line.clicked() {
                    *is_hidden = !*is_hidden;
                    self.place.ticked = Some(rank);
                    pressed = Some(rank);
                }
            }
            if spare > 0.0 {
                // `add_space` n'agrandirait pas ce qui défile.
                ui.allocate_exact_size(vec2(1.0, spare), Sense::hover());
            }
        });
        if is_empty {
            say(ui, texts::NOTHING, regular(TEXT), palette.ink);
        }
        if let Some(rank) = pressed {
            if rank == 2 {
                self.numbers = Some(wish.hides_numbers);
            } else if !self.wish.hidden.any() {
                // Masquer de nouveau des noms ou des adresses masque de nouveau les numéros.
                self.numbers.take_if(|hides| !*hides);
            }
            self.wants(wish);
            self.follow();
            ui.ctx().request_repaint();
        }
    }
}

/// Ce texte sur une ligne, à la longueur d'un champ.
fn one_line(text: &str) -> String {
    let plain = text.chars().map(|own| if own.is_control() { ' ' } else { own });
    plain
        .take(sheets::MAX_FIELD)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Vrai si la fenêtre prend toute cette largeur, puis ses tailles : voir [`SIZE`].
fn sizes(width: f32) -> (bool, (f32, f32, f32)) {
    (width < NARROW, SIZE[usize::from(width >= WIDE)])
}

/// L'écran, et la place qu'aura l'aperçu.
fn sight(ctx: &Context) -> Sight {
    let screen = asking::room(ctx).width() - 2.0 * asking::MARGIN;
    let (is_narrow, (width, formats, gap)) = sizes(asking::room(ctx).width());
    let width = if is_narrow {
        screen - 2.0
    } else {
        (screen - 26.0).min(width - 2.0 * asking::MARGIN) - formats - gap
    };
    Sight {
        density: ctx.pixels_per_point().into(),
        side: ctx.input(|input| input.max_texture_side).min(8_192) as u32,
        room: (width.max(1.0).into(), PREVIEW.into()),
    }
}

/// La place de l'aperçu. Puis de combien il glisse : à la souris, ou par les flèches quand le clavier est dessus.
fn stage(ui: &mut Ui, height: f32, is_part: bool) -> (Rect, Response, egui::Vec2) {
    let sense = if is_part { Sense::drag() } else { Sense::hover() };
    let (rect, plan) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
    plan.widget_info(|| WidgetInfo::labeled(Role::Image, true, texts::PREVIEW));
    clip_node(ui, &plan);
    into_view(&plan);
    let mut by = plan.drag_delta();
    if plan.has_focus() {
        let arrows = egui::EventFilter {
            vertical_arrows: true,
            horizontal_arrows: true,
            ..egui::EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(plan.id, arrows));
        let count = |key| {
            let count = ui.input_mut(|input| input.count_and_consume_key(egui::Modifiers::NONE, key));
            count as f32 * SLIDE
        };
        // La flèche dit vers où l'on regarde : le plan va de l'autre côté.
        by.x += count(egui::Key::ArrowLeft) - count(egui::Key::ArrowRight);
        by.y += count(egui::Key::ArrowUp) - count(egui::Key::ArrowDown);
    }
    (rect, plan, by)
}

/// Le tour de l'aperçu, et celui du clavier.
fn edge(ui: &mut Ui, palette: &Palette, rect: Rect, plan: &Response) {
    let line = Stroke::new(1.0, palette.border);
    ui.painter().rect_stroke(rect, 0, line, StrokeKind::Inside);
    focus_ring(ui, plan, rect, palette);
    ui.add_space(6.0);
}

/// Une case d'un lot à venir, grisée. `at` : son bord gauche, à mi-hauteur. Rend son bord droit.
fn later(ui: &Ui, palette: &Palette, name: &str, at: egui::Pos2) -> f32 {
    let faint = palette.surface.lerp_to_gamma(palette.second, 0.8);
    let text = ui.painter().layout_no_wrap(name.to_owned(), regular(TEXT), faint);
    let square = Rect::from_center_size(at + vec2(8.0, 0.0), vec2(16.0, 16.0));
    let place = pos2(square.right() + 8.0, at.y - text.size().y / 2.0);
    let whole = square.union(Rect::from_min_size(place, text.size()));
    // Le gris seul ne suffit pas à dire qu'elle ne sert pas encore, surtout en contraste élevé : des tirets, comme pour le PDF.
    for dash in dashes(square.round_to_pixels(ui.pixels_per_point())) {
        ui.painter().rect_filled(dash, 0, palette.outline);
    }
    ui.painter().galley(place, text, faint);
    let response = ui.interact(whole, ui.scope_id().with(name), Sense::hover());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, false, false, name));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(SOON.to_owned()));
    clip_node(ui, &response);
    response.on_hover_text(SOON);
    whole.right()
}

/// Le tour d'une case en tirets : trois par côté, séparés de deux pixels, et les quatre coins pleins.
fn dashes(square: Rect) -> Vec<Rect> {
    let mut all = Vec::new();
    for along in [0.0, 6.0, 12.0] {
        let along = along * square.width() / 16.0;
        let long = square.width() / 4.0;
        for across in [0.0, square.width() - 1.0] {
            all.push(Rect::from_min_size(
                square.min + vec2(along, across),
                vec2(long, 1.0),
            ));
            all.push(Rect::from_min_size(
                square.min + vec2(across, along),
                vec2(1.0, long),
            ));
        }
    }
    all
}

/// Une colonne qui défile à cette place. Rend de combien elle est descendue.
fn column(
    ui: &mut Ui,
    palette: &Palette,
    name: &str,
    place: Rect,
    goes: Option<f32>,
    content: impl FnOnce(&mut Ui),
) -> f32 {
    let whole = place.with_max_x(place.right() + BAR);
    let mut own = ui.new_child(egui::UiBuilder::new().max_rect(whole));
    let mut area = ScrollArea::vertical()
        .id_salt(name)
        .max_height(place.height())
        .min_scrolled_height(place.height())
        .auto_shrink(false);
    if let Some(goes) = goes {
        area = area.vertical_scroll_offset(goes);
    }
    let shown = area.show(&mut own, |ui| {
        let size = vec2(place.width(), f32::INFINITY);
        let own = Rect::from_min_size(ui.next_widget_position(), size);
        ui.scope_builder(egui::UiBuilder::new().max_rect(own), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            content(ui);
        });
    });
    scroll_edge(&own, palette, &shown);
    shown.state.clamped_offset().y
}

/// L'avis sur ce qui ressemble encore à une valeur masquée : quelques lignes, et un bouton pour les voir toutes. `height` : la hauteur de
/// la partie droite. L'avis en laisse assez pour que les cases à cocher restent visibles.
fn warned(ui: &mut Ui, palette: &Palette, left: &[Left], height: f32, place: &mut Place) {
    let foot = |cited| {
        if left.len() > cited {
            SMALL_HEIGHT + 3.0
        } else {
            0.0
        }
    };
    let width = ui.available_width();
    let fits = |cited: &usize| {
        let lines = texts::left(left, *cited);
        tall(ui, width, texts::LEFT, &lines) + foot(*cited) <= height / 2.0
    };
    let cited = (2..=texts::CITED).rev().find(fits).unwrap_or(1);
    let is_unfolded = place.is_unfolded && left.len() > cited;
    let room = height * UNFOLDED - tall(ui, width, texts::LEFT, &[]) - foot(0);
    framed_with(ui, palette, texts::LEFT, true, |ui| {
        if is_unfolded {
            let lines = texts::left(left, left.len());
            let whole = tall(ui, width, "", &lines) - tall(ui, width, "", &[]);
            list(ui, palette, &lines, whole.min(room), place);
        } else {
            dotted(ui, palette, &texts::left(left, cited), WARNED);
        }
        if left.len() <= cited {
            return;
        }
        let text = if is_unfolded {
            texts::FEWER.to_owned()
        } else {
            texts::others(left.len() - cited)
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(WARNED + DOTTED - BUTTON);
            let button = Button::text(&text, Look::Bare).small();
            // La flèche dit qu'il y a une suite.
            let button = if is_unfolded { button } else { button.opens_list() };
            let button = button.show(ui, palette);
            if !is_unfolded && std::mem::take(&mut place.calls) {
                button.request_focus();
            }
            if button.clicked() {
                (place.is_unfolded, place.listed, place.calls) = (!is_unfolded, 0.0, true);
                ui.ctx().request_repaint();
            }
        });
    });
}

/// Toutes ces lignes, dans une place qui défile. Elle prend le clavier : les flèches, une page, le début et la fin.
fn list(ui: &mut Ui, palette: &Palette, lines: &[String], room: f32, place: &mut Place) {
    let from = ui.next_widget_position() + vec2(WARNED, 0.0);
    let whole = Rect::from_min_size(from, vec2(ui.available_width() - WARNED, room.max(ROW)));
    let id = ui.scope_id().with("liste des avis");
    let mut own = ui.new_child(egui::UiBuilder::new().max_rect(whole));
    let mut to = place.listed;
    if own.memory(|memory| memory.has_focus(id)) {
        let filter = egui::EventFilter {
            vertical_arrows: true,
            ..egui::EventFilter::default()
        };
        own.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        let page = whole.height() - ROW;
        for (key, by) in [
            (egui::Key::ArrowDown, ROW),
            (egui::Key::ArrowUp, -ROW),
            (egui::Key::PageDown, page),
            (egui::Key::PageUp, -page),
            (egui::Key::End, f32::INFINITY),
            (egui::Key::Home, f32::NEG_INFINITY),
        ] {
            let count = own.input_mut(|input| input.count_and_consume_key(egui::Modifiers::NONE, key));
            if count > 0 {
                to = (to + by * count as f32).clamp(0.0, place.lowest);
            }
        }
    }
    let mut area = ScrollArea::vertical()
        .id_salt("toute la liste")
        .max_height(whole.height())
        .auto_shrink([false, true]);
    if to != place.listed {
        area = area.vertical_scroll_offset(to);
    }
    scroll_style(&mut own, palette, 6.0);
    let shown = area.show(&mut own, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        dotted(ui, palette, lines, 0.0);
    });
    place.listed = shown.state.clamped_offset().y;
    place.lowest = (shown.content_size.y - shown.inner_rect.height()).max(0.0);
    scroll_edge(&own, palette, &shown);
    let inner = shown.inner_rect;
    ui.allocate_rect(inner, Sense::hover());
    let all = ui.interact(inner, id, Sense::focusable_noninteractive());
    all.widget_info(|| WidgetInfo::labeled(Role::List, true, texts::LEFT));
    if std::mem::take(&mut place.calls) {
        all.request_focus();
    }
    focus_ring(ui, &all, inner.expand2(vec2(5.0, 1.0)), palette);
}

/// La hauteur d'un petit texte de cette largeur.
fn lines(ui: &Ui, text: &str, width: f32) -> f32 {
    let galley = ui
        .painter()
        .layout(text.to_owned(), regular(SMALL), Color32::BLACK, width);
    galley.size().y
}

/// La hauteur que prendra un avis de cette largeur.
fn tall(ui: &Ui, width: f32, heading: &str, lines: &[String]) -> f32 {
    let room = width - 24.0 - WARNED;
    let height = |text: &str, font, room| {
        let galley = ui.painter().layout(text.to_owned(), font, Color32::BLACK, room);
        galley.size().y
    };
    let under = lines
        .iter()
        .map(|line| height(line, regular(TEXT), room - DOTTED) + 3.0);
    height(heading, strong(TEXT), room) + under.sum::<f32>() + 18.0
}

/// Le titre d'une partie, et ce qui se dit à droite.
fn title(ui: &mut Ui, palette: &Palette, text: &str, beside: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), strong(TEXT), palette.ink);
    let (rect, label) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, text));
    clip_node(ui, &label);
    ui.painter().galley(rect.min, galley, palette.ink);
    if beside.is_empty() {
        return;
    }
    let galley = ui
        .painter()
        .layout_no_wrap(beside.to_owned(), regular(SMALL), palette.second);
    let place = egui::Align2::RIGHT_CENTER.anchor_size(rect.right_center(), galley.size());
    let node = ui.interact(place, ui.scope_id().with(beside), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Label, true, beside));
    clip_node(ui, &node);
    ui.painter().galley(place.min, galley, palette.second);
}

/// Un format : son rond, son nom et ce qu'il permet, puis ce qui s'en écrit.
fn card(ui: &mut Ui, palette: &Palette, (name, help, shown): (&str, &str, &str), is_on: bool) -> Response {
    let whole = ui.available_width();
    let (left, pad) = (36.0, 9.0);
    let lay = |text: &str, font, tint| {
        let room = whole - left - 10.0;
        ui.painter().layout(text.to_owned(), font, tint, room)
    };
    let first = lay(name, strong(TEXT), palette.ink);
    let under = lay(shown, regular(SMALL), palette.second);
    let height = first.size().y + 2.0 + under.size().y + 2.0 * pad;
    let (_, rect) = ui.allocate_space(vec2(whole, height));
    let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
    let spoken = format!("{name}. {help}");
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, &spoken));
    clip_node(ui, &response);
    into_view(&response);
    let painter = ui.painter();
    let round = pos2(rect.left() + 19.0, rect.top() + pad + first.size().y / 2.0);
    let wide = if is_on || response.hovered() { 2.0 } else { 1.0 };
    let line = Stroke::new(wide, if is_on { palette.ink } else { palette.border });
    painter.rect(rect, RADIUS_TOUCH, palette.field, line, StrokeKind::Inside);
    // Retenu : un anneau épais, qui reste dans la même place.
    let (radius, wide) = if is_on { (5.5, 5.0) } else { (7.5, 1.0) };
    painter.circle_stroke(round, radius, Stroke::new(wide, palette.ink));
    let at = rect.min + vec2(left, pad);
    let below = first.size().y + 2.0;
    painter.galley(at, first, palette.ink);
    painter.galley(at + vec2(0.0, below), under, palette.second);
    focus_ring(ui, &response, rect, palette);
    response
}

/// Ce qu'il faut savoir, dans son cadre. `warns` : avec le triangle, sur un fond orangé.
fn framed(ui: &mut Ui, palette: &Palette, heading: &str, lines: &[String], warns: bool) {
    let indent = if warns { WARNED } else { 0.0 };
    framed_with(ui, palette, heading, warns, |ui| {
        dotted(ui, palette, lines, indent)
    });
}

/// Des lignes, chacune après son point.
fn dotted(ui: &mut Ui, palette: &Palette, lines: &[String], indent: f32) {
    for line in lines {
        dot(ui, palette, (line, line), indent);
    }
}

/// Une ligne après son point : ce qui s'écrit, puis ce que dit le lecteur d'écran.
fn dot(ui: &mut Ui, palette: &Palette, (text, spoken): (&str, &str), indent: f32) -> Response {
    let own = spoken_as(ui, (text, spoken), regular(TEXT), palette.ink, indent + DOTTED);
    let at = pos2(own.rect.left() + indent + 5.0, own.rect.top() + 9.0);
    ui.painter().circle_filled(at, 2.0, palette.ink);
    own
}

/// Un cadre, son titre, et ce qui vient dessous.
fn framed_with(ui: &mut Ui, palette: &Palette, heading: &str, warns: bool, content: impl FnOnce(&mut Ui)) {
    let is_contrast = palette.scene == kyf_scene::theme::Theme::Contrast;
    let (fill, edge) = match (warns, is_contrast) {
        (true, false) => (
            palette.surface.lerp_to_gamma(palette.warning, 0.14),
            palette.warning,
        ),
        (true, true) => (palette.surface, palette.warning),
        (false, _) => (palette.field, palette.border),
    };
    // Le fond se pose après avoir mesuré ce qu'il contient.
    let under = ui.painter().add(Shape::Noop);
    let whole = ui.available_width();
    let corner = ui.next_widget_position();
    let indent = if warns { WARNED } else { 0.0 };
    let place = Rect::from_min_size(corner + vec2(12.0, 9.0), vec2(whole - 24.0, f32::INFINITY));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place));
    child.spacing_mut().item_spacing.y = 3.0;
    let first = paragraph(&mut child, heading, strong(TEXT), palette.ink, indent);
    content(&mut child);
    let size = vec2(whole, child.min_rect().height() + 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if warns {
        let at = pos2(first.left() + 8.0, first.top() + 9.0);
        Glyph::Warning.paint_in(ui.painter(), at, 17.0, palette.warning);
    }
    let line = Stroke::new(1.0, edge);
    ui.painter().set(
        under,
        egui::epaint::RectShape::new(rect, RADIUS_TOUCH, fill, line, StrokeKind::Inside),
    );
}

/// Un paragraphe en retrait, lu d'un seul tenant.
fn paragraph(ui: &mut Ui, text: &str, font: egui::FontId, color: Color32, indent: f32) -> Rect {
    spoken_as(ui, (text, text), font, color, indent).rect
}

/// Pareil, quand le lecteur d'écran en dit davantage.
fn spoken_as(
    ui: &mut Ui,
    (text, spoken): (&str, &str),
    font: egui::FontId,
    color: Color32,
    indent: f32,
) -> Response {
    let whole = ui.available_width();
    let galley = ui.painter().layout(text.to_owned(), font, color, whole - indent);
    let (rect, label) = ui.allocate_exact_size(vec2(whole, galley.size().y), Sense::hover());
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, spoken));
    clip_node(ui, &label);
    ui.painter().galley(rect.min + vec2(indent, 0.0), galley, color);
    label
}

/// Une valeur, et sa case « Masquer » : toute la ligne la coche.
fn row(ui: &mut Ui, palette: &Palette, text: &str, is_hidden: bool) -> Response {
    let size = vec2(ui.available_width(), ROW);
    let (_, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, ui.scope_id().with(text), Sense::click());
    let spoken = format!("{}\u{a0}: {text}", texts::HIDE);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, is_hidden, &spoken));
    clip_node(ui, &response);
    let painter = ui.painter();
    painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.rule));
    let lay = |text: &str| painter.layout_no_wrap(text.to_owned(), regular(TEXT), palette.ink);
    let (value, hide) = (lay(text), lay(texts::HIDE));
    let middle = rect.center().y;
    let top = |height: f32| middle - height / 2.0;
    painter.galley(pos2(rect.left() + 2.0, top(value.size().y)), value, palette.ink);
    let left = rect.right() - 4.0 - hide.size().x;
    painter.galley(pos2(left, top(hide.size().y)), hide, palette.ink);
    let square = Rect::from_center_size(pos2(left - 17.0, middle), vec2(16.0, 16.0));
    let edge = Stroke::new(if response.hovered() { 2.0 } else { 1.0 }, palette.ink);
    let fill = if is_hidden { palette.ink } else { palette.field };
    painter.rect(square, RADIUS_TOUCH, fill, edge, StrokeKind::Inside);
    if is_hidden {
        Glyph::Check.paint_in(painter, square.center(), 14.0, palette.on_ink);
    }
    focus_ring(ui, &response, rect.shrink(1.0), palette);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Des coins ouverts laisseraient quatre traits épars à la place d'une case.
    #[test]
    fn une_case_en_tirets_garde_ses_coins() {
        let square = Rect::from_min_size(pos2(10.0, 20.0), vec2(16.0, 16.0));
        let all = dashes(square);
        let is_inked = |x: f32, y: f32| all.iter().any(|dash| dash.contains(pos2(10.5 + x, 20.5 + y)));
        for (x, y) in [(0.0, 0.0), (15.0, 0.0), (0.0, 15.0), (15.0, 15.0)] {
            assert!(is_inked(x, y), "{x} {y}");
        }
        let side: String = (0..16)
            .map(|x| if is_inked(x as f32, 0.0) { '#' } else { '.' })
            .collect();
        assert_eq!(side, "####..####..####");
        assert!(!is_inked(8.0, 8.0) && all.iter().all(|dash| square.contains_rect(*dash)));
    }
    use egui_kittest::kittest::Queryable;
    use kyf_app::exporting::Unwritten;
    use kyf_app::samples::siege;
    use kyf_app::session::Session;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Avance jusqu'à ce que ce soit vrai.
    fn until(own: &mut Exporting, ctx: &Context, is_so: impl Fn(&Exporting) -> bool) -> Option<Told> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            let told = own.tick(ctx);
            if told.is_some() || is_so(own) {
                return told;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("rien n'arrive");
    }

    /// Une feuille qui ne se dessine pas le dit à sa place, au lieu de laisser la précédente ou rien.
    #[test]
    fn une_feuille_qui_echoue_se_dit_a_sa_place() {
        let album = Arc::new(sheets::Album::default());
        let own = Exporting {
            picture: Some(Picture::new(&Context::default(), &siege_shot())),
            ..Exporting::default()
        };
        let mut has_fonts = false;
        let mut window = egui_kittest::Harness::builder().build_ui_state(
            |ui, own: &mut Exporting| {
                // Les polices servent dès l'image suivante : rien ne s'écrit avant elles.
                if !std::mem::replace(&mut has_fonts, true) {
                    crate::theme::install(ui.ctx());
                    return;
                }
                own.tick(ui.ctx());
                own.sheet(ui, &Palette::of(Theme::Light), &album, 200.0);
            },
            own,
        );
        let start = Instant::now();
        while window.query_all_by_label(texts::LOST_SHEET).next().is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "rien ne se dit");
            std::thread::sleep(Duration::from_millis(5));
            window.step();
        }
        assert!(window.state().picture.is_none());
    }

    /// Une image, la plus petite qui soit.
    fn siege_shot() -> Shot {
        let session = Session::new(siege().unwrap());
        let subject = Subject {
            saving: session.saving(),
            name: "Siège".to_owned(),
        };
        let wish = Wish::new(Format::Svg, Hidden::default());
        let made = exporting::make(&subject, wish, Sight::default(), &|| false);
        made.ok().and_then(|made| made.shot).unwrap()
    }

    #[test]
    fn l_image_ne_quitte_pas_les_bords_de_sa_place() {
        let room = vec2(300.0, 100.0);
        let at = |size, slid| lay(room, size, slid).1;
        // Petite : au centre, et rien ne la déplace.
        let small = vec2(100.0, 50.0);
        assert_eq!(at(small, vec2(40.0, -40.0)), vec2(100.0, 25.0));
        // Grande : en haut, au milieu, puis jusqu'à ses bords.
        let large = vec2(500.0, 400.0);
        assert_eq!(at(large, egui::Vec2::ZERO), vec2(-100.0, 0.0));
        assert_eq!(at(large, vec2(900.0, 900.0)), vec2(0.0, 0.0));
        assert_eq!(at(large, vec2(-900.0, -900.0)), vec2(-200.0, -300.0));
    }

    /// On passe à un autre format, puis on revient à celui qui est prêt, avant que l'autre le soit : il le reste. Sinon, le bouton se grise
    /// sous le clic, ou la place que Windows vient de donner ne sert à rien, sans un mot.
    #[test]
    fn revenir_a_un_format_pret_le_laisse_pret() {
        let ctx = Context::default();
        let mut own = Exporting::default();
        own.set_writer(Arc::new(|_| Ok(())));
        let subject = Subject {
            saving: Session::new(siege().unwrap()).saving(),
            name: "Plan".to_owned(),
        };
        own.begin(subject, Secrecy::Ordinary, None);
        until(&mut own, &ctx, |own| own.ready().is_some());
        // Le tableau et le PDF, dans les deux sens, comme les autres.
        for (ready, other) in [
            (Format::Kyftopo, Format::Visio),
            (Format::Pdf, Format::Csv),
            (Format::Csv, Format::Pdf),
            (Format::Kyftopo, Format::Pdf),
        ] {
            let into = |own: &Exporting, format| Wish {
                format,
                ..own.wish.clone()
            };
            own.wants(into(&own, ready));
            until(&mut own, &ctx, |own| own.ready().is_some());
            own.wants(into(&own, other));
            own.tick(&ctx);
            assert!(own.making.is_some() && own.ready().is_none());
            own.wants(into(&own, ready));
            until(&mut own, &ctx, |own| {
                assert!(own.ready().is_some(), "{other:?} a pris la place de {ready:?}");
                own.making.is_none()
            });
        }
        own.place(&ctx, Path::new("Copie"), Vec::new());
        let told = until(&mut own, &ctx, |_| false);
        assert!(matches!(told, Some(Told::Written(..))));
    }

    /// Un schéma ouvert entre la question « Remplacer ? » et le oui : son fichier compte, avec les dessins importés depuis.
    #[test]
    fn le_oui_recompte_les_schemas_ouverts() {
        let ctx = Context::default();
        let orders = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&orders);
        let mut own = Exporting::default();
        own.set_writer(Arc::new(move |order| {
            seen.lock().unwrap().push(order.clone());
            if order.replaces {
                Ok(())
            } else {
                Err(Unwritten::Exists)
            }
        }));
        let subject = Subject {
            saving: Session::new(siege().unwrap()).saving(),
            name: "Plan".to_owned(),
        };
        own.begin(subject, Secrecy::Ordinary, None);
        until(&mut own, &ctx, |own| own.ready().is_some());
        let before = PathBuf::from("avant.kyftopo");
        own.place(&ctx, Path::new("Copie"), vec![before.clone()]);
        until(&mut own, &ctx, |own| matches!(own.step, Some(Step::Refused(..))));
        let Some(Step::Refused(order, Unwritten::Exists)) = &own.step else {
            panic!("la question ne se pose pas");
        };
        let mut order = (**order).clone();
        order.replaces = true;
        let (since, drawing) = (PathBuf::from("Copie.kyftopo"), PathBuf::from("plan.vsdx"));
        own.spare(drawing.clone());
        own.again(&ctx, order, vec![before.clone(), since.clone()]);
        let told = until(&mut own, &ctx, |_| false);
        assert!(matches!(told, Some(Told::Written(..))));
        let orders = orders.lock().unwrap();
        assert_eq!(orders[0].open, orders[1].open[..1]);
        assert_eq!(orders[1].open, [before, since]);
        assert_eq!(orders[1].imported, [drawing]);
    }
}
