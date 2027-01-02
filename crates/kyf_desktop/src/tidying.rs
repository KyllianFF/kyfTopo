//! L'aperçu d'un rangement (planche 2I) : le calcul sur un autre fil, le plan remis en ordre, les anciennes places en tirets, et le bandeau
//! qui garde ou refuse.
//!
//! Le schéma ouvert n'est ni changé ni déplacé : on regarde deux copies, l'une d'avant, l'autre d'après.

use crate::bar::{Bars, EDGE, FOOTER, MEDIUM};
use crate::canvas::viewer::{Glide, Tidied, Viewer};
use crate::input;
use crate::theme::{self, Palette, RADIUS_PANEL, TEXT, regular, shadow, strong};
use crate::widgets::{Button, Glyph, HEIGHT, ISLAND_PAD, Look, SMALL_HEIGHT, announce, bound, panel_frame};
use crate::worker::{Wake, scrap};
use eframe::egui::{
    self, Align2, Color32, Context, Event, Galley, Id, Key, Order, Popup, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use kyf_app::model::Position;
use kyf_app::plan::Version;
use kyf_app::session::{Insets, Refused, Session};
use kyf_app::shortcuts::{self, Action, Chord};
use kyf_app::tidy::{self, Fixed, Move, Order as Job, Preview, Wish};
use kyf_app::{device_side, model::DeviceSize};
use kyf_scene::{Point, Token};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

/// Avant de dire qu'un calcul dure, en secondes.
const PATIENCE: f64 = 1.0;
/// Le temps que mettent les équipements pour aller à leur place, en secondes.
const GLIDES: f64 = 0.2;
/// Le cadre d'une ancienne place, dans l'unité du plan.
const PLACE: Vec2 = vec2(42.0, 40.0);
/// Le trait de ce cadre, puis de celui que l'on regarde ; le plan se voit autour de ce dernier.
const LINE: f32 = 1.25;
const LOOKED: f32 = 2.0;
const HALO: f32 = 2.0;
/// Ses tirets, et leur écart ; plus courts sur un petit cadre.
const DASH: (f32, f32) = (4.0, 3.0);
const SHORT: (f32, f32) = (2.5, 2.0);
/// Plus petits, ou plus nombreux, ces cadres ont un trait plein : des tirets ne s'y verraient pas.
const DASHED: (f32, usize) = (10.0, 600);
/// Plus petits encore, ils ne se dessinent pas.
const SEEN: f32 = 5.0;
/// Le cadenas d'un équipement verrouillé, plus petit sur un petit équipement, et la taille de celui-ci à partir de laquelle il se pose.
const LOCK: (f32, f32) = (20.0, 14.0);
const FROM: f32 = 14.0;
/// Autour du texte du bandeau.
const SIDE: f32 = 12.0;
/// Entre deux boutons.
const GAP: f32 = 8.0;
/// Combien la molette rapproche.
const WHEEL: f64 = 0.0045;

/// Le nom du bandeau, puis du message d'attente, pour egui.
const BAND: &str = "Aperçu du rangement";
const WAITING: &str = "Rangement en cours";

/// Ce que l'on répond à l'aperçu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Écrire les nouvelles places.
    Keep,
    /// Ne rien changer.
    Refuse,
    /// Regarder plutôt le même avec des câbles à angle.
    Angled,
}

/// Comment un calcul finit.
pub enum End {
    /// Il y a de quoi montrer, ou rien à faire.
    Ready(Box<Preview>),
    /// Le schéma n'en veut pas.
    Refused(Refused),
    /// Le calcul s'est arrêté sur une faute.
    Failed,
}

/// Ce que fait le fil : voir [`Job::compute`].
pub type Compute = fn(Job, &AtomicBool) -> Result<Option<Preview>, Refused>;

/// Un calcul en route.
struct Run {
    version: Version,
    /// De quoi le refaire.
    wish: Wish,
    stop: Arc<AtomicBool>,
    result: Receiver<Result<Option<Preview>, Refused>>,
    since: f64,
}

/// L'aperçu à l'écran.
struct Shown {
    preview: Preview,
    /// Le schéma tel qu'il est, puis tel qu'il serait.
    looks: [Session; 2],
    is_before: bool,
    /// D'où vient chaque équipement, par son identifiant.
    from: HashMap<String, Point>,
    /// L'heure de sa première image.
    opened: Option<f64>,
    /// La place pour laquelle l'aperçu est cadré, tant que l'on n'y a pas touché.
    fitted: Option<Vec2>,
    /// L'ancien plan n'y tenait pas : il a son propre cadrage.
    is_apart: bool,
    /// Le clavier va sur « Garder » dès que le bandeau a sa place.
    takes: bool,
    viewer: Viewer,
    /// Ce qui avait le clavier avant.
    before: Option<Id>,
}

/// Le rangement demandé, d'une image à l'autre.
pub struct Tidying {
    compute: Compute,
    run: Option<Run>,
    shown: Option<Box<Shown>>,
    /// Ce qui reprend le clavier à la prochaine image du plan.
    returns: Option<Id>,
}

impl Default for Tidying {
    fn default() -> Self {
        Self::with(Job::compute)
    }
}

impl Tidying {
    /// Avec un autre calcul, pour les essais.
    pub fn with(compute: Compute) -> Self {
        Self {
            compute,
            run: None,
            shown: None,
            returns: None,
        }
    }

    /// Lance ce calcul, à la place d'un autre. Faux si aucun fil ne peut le faire.
    pub fn start(&mut self, ctx: &Context, job: Job) -> bool {
        self.close();
        let (version, wish) = (job.version(), job.wish().clone());
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, result) = channel();
        let (compute, own, wake) = (self.compute, Arc::clone(&stop), ctx.clone());
        let work = move || {
            // Lâché en dernier : le résultat est là, ou ne viendra plus, quand la fenêtre se réveille.
            let _wake = Wake(wake);
            let sender = sender;
            // Plus personne n'écoute si l'on a arrêté ce calcul.
            let _ = sender.send(compute(job, &own));
        };
        let is_started = thread::Builder::new()
            .name("rangement".to_owned())
            .spawn(work)
            .is_ok();
        let since = ctx.input(|input| input.time);
        self.run = is_started.then_some(Run {
            version,
            wish,
            stop,
            result,
            since,
        });
        is_started
    }

    /// Vrai si un calcul est en route.
    pub fn is_busy(&self) -> bool {
        self.run.is_some()
    }

    /// Refait le calcul si le schéma a changé depuis : il ne vaudrait plus rien. Faux si ce n'est plus possible. Sur une autre page, il
    /// s'arrête.
    pub fn follow(&mut self, ctx: &Context, session: &Session) -> Result<bool, Refused> {
        if self.run.as_ref().is_some_and(|run| !run.wish.is_here(session)) {
            self.stop();
        }
        let Some(run) = self.run.take_if(|run| run.version != session.version()) else {
            return Ok(true);
        };
        run.stop.store(true, Ordering::Relaxed);
        let Some(job) = Job::again(session, &run.wish)? else {
            return Ok(false);
        };
        let is_started = self.start(ctx, job);
        if let Some(own) = &mut self.run {
            // L'attente a commencé avec le premier.
            own.since = run.since;
        }
        Ok(is_started)
    }

    /// Ce que rend le calcul, s'il vient de finir.
    pub fn poll(&mut self) -> Option<End> {
        let run = self.run.as_ref()?;
        let end = match run.result.try_recv() {
            Ok(Ok(Some(preview))) => Some(End::Ready(Box::new(preview))),
            Ok(Ok(None)) => None,
            Ok(Err(refused)) => Some(End::Refused(refused)),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Some(End::Failed),
        };
        self.run = None;
        end
    }

    /// Arrête le calcul, s'il y en a un.
    pub fn stop(&mut self) {
        if let Some(run) = self.run.take() {
            run.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Montre cet aperçu. `before` : ce qui avait le clavier.
    pub fn open(&mut self, preview: Preview, before: Option<Id>) {
        let notes = preview.notes().iter();
        let notes = notes.map(|(id, by)| (id.to_string(), Point::new(-by.x, -by.y)));
        let from = preview.moves().iter().map(|own| {
            let by = Point::new(own.from.x - own.to.x, own.from.y - own.to.y);
            (own.id.as_str().to_owned(), by)
        });
        self.shown = Some(Box::new(Shown {
            looks: preview.looks(),
            is_before: false,
            from: from.chain(notes).collect(),
            opened: None,
            fitted: None,
            is_apart: false,
            takes: true,
            viewer: Viewer::default(),
            before,
            preview,
        }));
    }

    /// Montre à sa place le même aperçu, avec des câbles à angle.
    pub fn show_angled(&mut self) {
        if let Some(shown) = self.shown.take() {
            let Shown {
                preview,
                looks,
                before,
                ..
            } = *shown;
            scrap(looks);
            if let Some(angled) = preview.into_angled() {
                self.open(angled, before);
            }
        }
    }

    /// Vrai si l'aperçu à l'écran vaut encore : voir [`Preview::holds`]. `None` : il n'y en a pas.
    pub fn holds(&self, session: &Session) -> Option<bool> {
        self.shown.as_ref().map(|shown| shown.preview.holds(session))
    }

    /// Écrit l'aperçu dans ce schéma, à la même vue : l'image ne bouge pas. Voir [`Preview::keep`].
    pub fn keep(&self, session: &mut Session) -> Result<Option<kyf_app::texts::Notice>, Refused> {
        let Some(shown) = &self.shown else {
            return Ok(None);
        };
        let said = shown.preview.keep(session)?;
        if said.is_some() {
            let [_, after] = &shown.looks;
            session.resize(after.size().x, after.size().y);
            session.set_view(after.view());
        }
        Ok(said)
    }

    /// Ferme tout. Rien n'a changé.
    pub fn close(&mut self) {
        self.stop();
        if let Some(shown) = self.shown.take() {
            self.returns = shown.before;
            // Deux plans entiers : les détruire prend le temps d'une image.
            scrap(shown.preview);
            scrap(shown.looks);
        }
    }

    /// Rend le clavier d'où il venait, une fois l'aperçu fermé.
    pub fn give_keyboard_back(&mut self, ctx: &Context) {
        if let Some(id) = self.returns.take() {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
    }

    /// Dit qu'un calcul dure, avec de quoi l'arrêter : son bas est à cette hauteur. Ne se montre qu'au bout d'une seconde.
    pub fn wait(&mut self, ui: &Ui, palette: &Palette, center: f32, bottom: f32) {
        let now = ui.input(|input| input.time);
        let left = self.run.as_ref().map(|run| run.since + PATIENCE - now);
        let is_late = left.is_some_and(|left| left <= 0.0);
        let said = if is_late { tidy::WAIT } else { "" };
        announce(ui, "rangement", ui.max_rect().min, said);
        if let Some(left) = left.filter(|left| *left > 0.0) {
            ui.ctx().request_repaint_after_secs(left as f32);
        }
        if !is_late {
            return;
        }
        let area = egui::Area::new(Id::unique(WAITING))
            .accessible_name(WAITING)
            .role(Role::Group)
            .order(Order::Foreground)
            .fixed_pos(pos2(center, bottom))
            .pivot(Align2::CENTER_BOTTOM)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let is_stopped = raised(palette)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = GAP + 3.0;
                        ui.horizontal(|ui| {
                            let (place, _) = ui.allocate_exact_size(vec2(23.0, SMALL_HEIGHT), Sense::hover());
                            let at = place.right_center() - vec2(8.0, 0.0);
                            Glyph::Info.paint(ui.painter(), at, palette.second);
                            let galley = lay(ui, "", tidy::WAIT, f32::INFINITY);
                            let size = vec2(galley.size().x, SMALL_HEIGHT);
                            let (place, text) = ui.allocate_exact_size(size, Sense::hover());
                            text.widget_info(|| WidgetInfo::labeled(Role::Label, true, tidy::WAIT));
                            write(ui, galley, place, palette.ink);
                            let stop = Button::text(tidy::STOP, Look::Framed).small();
                            stop.show(ui, palette).clicked()
                        })
                        .inner
                    })
                    .inner;
                bound(ui);
                is_stopped
            });
        if area.inner {
            self.stop();
            ui.ctx().request_repaint();
        }
    }

    /// Dessine l'aperçu à la place du plan et de la barre des outils. `is_asking` : une question est posée par-dessus. Rend la réponse.
    pub fn show(&mut self, ui: &mut Ui, palette: &Palette, bars: &Bars, is_asking: bool) -> Option<Answer> {
        let shown = self.shown.as_mut()?;
        let is_covered = is_asking || Popup::is_any_open(ui.ctx());
        let keyed = if is_covered { None } else { shown.keys(ui) };
        let band = Band::new(ui, shown);
        shown.plan(ui, palette, bars, &band);
        let answer = shown.band(ui, palette, band, is_asking);
        keyed.or(answer)
    }

    /// Le haut du bandeau : un message se pose au-dessus.
    pub fn top(&self, ui: &Ui) -> f32 {
        let band = self.shown.as_ref().map(|shown| Band::new(ui, shown).size().y);
        ui.max_rect().bottom() - FOOTER - EDGE - band.unwrap_or_default()
    }

    /// Le grossissement du plan que montre l'aperçu.
    pub fn zoom(&self) -> f64 {
        self.shown.as_ref().map_or(1.0, |shown| shown.look().view().zoom)
    }

    /// Change ce grossissement, pour un bouton du pied.
    pub fn act(&mut self, action: Action) {
        if let Some(shown) = &mut self.shown {
            shown.zoom(action);
        }
    }
}

impl Shown {
    /// Celui que l'on regarde.
    fn look(&self) -> &Session {
        let [before, after] = &self.looks;
        if self.is_before { before } else { after }
    }

    fn look_mut(&mut self) -> &mut Session {
        let [before, after] = &mut self.looks;
        if self.is_before { before } else { after }
    }

    /// Entrée garde, Échap refuse, et les touches du zoom servent toujours. Le reste n'a pas d'effet.
    fn keys(&mut self, ui: &Ui) -> Option<Answer> {
        let is_free = ui.memory(|memory| memory.focused()).is_none();
        let (mut answer, mut actions) = (None, Vec::new());
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat,
                    modifiers,
                } = event
                else {
                    return true;
                };
                match key {
                    // La touche qui a choisi la ligne du menu est peut-être encore enfoncée : elle ne répond pas à l'aperçu.
                    Key::Enter | Key::Space if *repeat => return false,
                    Key::Escape => answer = Some(Answer::Refuse),
                    Key::Enter if is_free && modifiers.is_none() => answer = Some(Answer::Keep),
                    _ => {
                        let key = input::key(*key, *physical_key, *modifiers);
                        let chord = key.map(|key| Chord::new(input::mods(*modifiers), key));
                        let line = chord.and_then(shortcuts::find);
                        let zooms = [Action::ZoomIn, Action::ZoomOut, Action::ZoomReset, Action::Fit];
                        let Some(line) = line.filter(|line| zooms.contains(&line.action)) else {
                            return true;
                        };
                        actions.push(line.action);
                    }
                }
                false
            });
        });
        for action in actions {
            self.zoom(action);
        }
        // « Garder » attend que l'aperçu soit revenu.
        answer.filter(|answer| *answer == Answer::Refuse || !self.is_before)
    }

    fn zoom(&mut self, action: Action) {
        self.fitted = None;
        match action {
            Action::ZoomIn => self.look_mut().zoom_step(true),
            Action::ZoomOut => self.look_mut().zoom_step(false),
            Action::ZoomReset => self.look_mut().zoom_reset(),
            // Le cadrage d'arrivée revient : voir `place`.
            Action::Fit => self.fitted = Some(Vec2::ZERO),
            _ => {}
        }
    }

    /// Passe de l'aperçu à l'ancien plan, ou en revient. Le même endroit se compare ; mais si l'ancien plan n'y tient pas et que l'on n'a pas
    /// bougé, il se cadre à part.
    fn turn(&mut self, insets: Insets) {
        let view = self.look().view();
        let was_apart = std::mem::take(&mut self.is_apart);
        self.is_before = !self.is_before;
        let (is_before, is_fitted) = (self.is_before, self.fitted.is_some());
        let own = self.look_mut();
        if !is_before {
            if !was_apart {
                own.set_view(view);
            }
            return;
        }
        own.set_view(view);
        let (size, all) = (own.size(), own.plan().scene().on_screen(&view));
        let fits = all.is_none_or(|all| {
            all.min.x >= 0.0
                && all.min.y >= insets.top - f64::from(EDGE)
                && all.max.x <= size.x
                && all.max.y <= size.y - insets.bottom + f64::from(EDGE)
        });
        if is_fitted && !fits {
            own.fit(insets);
            self.is_apart = true;
        }
    }

    /// Cadre les deux plans pour cette fenêtre, tant que l'on n'a touché à rien.
    fn place(&mut self, size: Vec2, insets: Insets) {
        for look in &mut self.looks {
            look.resize(size.x.into(), size.y.into());
        }
        if self.fitted.is_some_and(|fitted| fitted != size) || self.opened.is_none() {
            let is_before = self.is_before;
            let [before, after] = &mut self.looks;
            after.fit(insets);
            if !is_before || !self.is_apart {
                before.set_view(after.view());
            } else {
                before.fit(insets);
            }
            self.fitted = Some(size);
        }
    }

    /// Le plan : on le déplace et on le grossit, sans rien y choisir.
    fn plan(&mut self, ui: &mut Ui, palette: &Palette, bars: &Bars, band: &Band) {
        let rect = ui.max_rect();
        let insets = insets(bars, band);
        self.place(rect.size(), insets);
        let plan = ui.interact(rect, Id::unique("Plan de l'aperçu"), Sense::DRAG);
        plan.widget_info(|| WidgetInfo::labeled(Role::Image, true, tidy::NAME));
        let by = plan.drag_delta();
        if by != Vec2::ZERO {
            self.look_mut().pan_by(by.x.into(), by.y.into());
            self.fitted = None;
        }
        let pointer = plan.hover_pos();
        if let Some(at) = pointer {
            let (turned, pinched) = ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
            let factor = (f64::from(turned) * WHEEL).exp() * f64::from(pinched);
            if factor != 1.0 {
                let at = at - rect.min;
                self.look_mut()
                    .zoom_by(factor, Point::new(at.x.into(), at.y.into()));
                self.fitted = None;
            }
        }
        let now = ui.input(|input| input.time);
        let opened = *self.opened.get_or_insert(now);
        if self.is_before {
            let [before, _] = &self.looks;
            self.viewer.paint_tidied(ui, rect, before, Tidied::default());
            return;
        }
        let share = if ui.global_style().animation_time > 0.0 {
            ((now - opened) / GLIDES).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        let [_, after] = &self.looks;
        let marks = Marks::new(rect, after, palette);
        let looked = pointer.filter(|_| share >= 1.0 && !plan.dragged());
        let looked = looked.and_then(|at| marks.looked(&self.preview, at));
        let glide = (share < 1.0).then(|| Glide {
            from: &self.from,
            // Il part vite et se pose doucement.
            share: 1.0 - (1.0 - share).powi(3),
        });
        if glide.is_some() {
            ui.ctx().request_repaint();
        }
        let under = marks.places(self.preview.moves());
        self.viewer.paint_tidied(ui, rect, after, Tidied { under, glide });
        let painter = ui.painter().with_clip_rect(rect);
        if let Some(own) = looked {
            painter.extend(marks.journey(own));
        }
        for own in self.preview.locked() {
            marks.lock(&painter, own, palette);
        }
    }

    /// Le bandeau : ce qui bouge, puis de quoi répondre.
    fn band(&mut self, ui: &Ui, palette: &Palette, band: Band, is_asking: bool) -> Option<Answer> {
        let said = if is_asking {
            String::new()
        } else {
            self.preview.spoken(self.is_before)
        };
        announce(ui, "aperçu", ui.max_rect().min, &said);
        let insets = band.insets(ui);
        let (is_before, size) = (self.is_before, band.size());
        let all = ui.max_rect();
        let corner = pos2(
            (all.center().x - size.x / 2.0).round(),
            (all.bottom() - FOOTER - EDGE - size.y).round(),
        );
        let area = egui::Area::new(Id::unique(BAND))
            .accessible_name(BAND)
            .role(Role::Group)
            .order(Order::Middle)
            .fixed_pos(corner)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(size, Sense::CLICK);
                raised(palette).paint_at(ui, rect);
                let asked = band.fill(ui, palette, rect, is_before);
                bound(ui);
                asked
            });
        let ([keep, turn, refuse], angled) = area.inner;
        if std::mem::take(&mut self.takes) && !is_asking {
            keep.request_focus();
            ui.ctx().request_repaint();
        }
        if turn.clicked() {
            self.turn(insets);
            ui.ctx().request_repaint();
        }
        if refuse.clicked() {
            Some(Answer::Refuse)
        } else if angled.is_some_and(|angled| angled.clicked()) {
            Some(Answer::Angled)
        } else {
            (keep.clicked() && !is_before).then_some(Answer::Keep)
        }
    }
}

/// Le cadre de ce qui est posé par-dessus le plan.
fn raised(palette: &Palette) -> egui::Frame {
    panel_frame(palette)
        .stroke(Stroke::new(1.0, palette.border))
        .shadow(shadow(palette))
        .corner_radius(RADIUS_PANEL)
        .inner_margin(ISLAND_PAD)
}

trait PaintAt {
    /// Peint ce cadre seul, à cette place.
    fn paint_at(&self, ui: &Ui, rect: Rect);
}

impl PaintAt for egui::Frame {
    fn paint_at(&self, ui: &Ui, rect: Rect) {
        ui.painter()
            .add(self.paint(rect.shrink2(self.inner_margin.sum() / 2.0)));
    }
}

/// Un texte dont le début est en gras, sur cette largeur au plus.
fn lay(ui: &Ui, start: &str, text: &str, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut put = |text: &str, font| {
        job.append(text, 0.0, egui::TextFormat::simple(font, Color32::PLACEHOLDER));
    };
    if !start.is_empty() {
        put(start, strong(TEXT));
        put(" ", regular(TEXT));
    }
    put(text, regular(TEXT));
    ui.painter().layout_job(job)
}

/// Écrit un texte au milieu de la hauteur de cette place.
fn write(ui: &Ui, galley: Arc<Galley>, place: Rect, ink: Color32) {
    let at = pos2(place.left(), (place.center().y - galley.size().y / 2.0).round());
    ui.painter().galley(at, galley, ink);
}

/// « Garder », « Voir avant » et « Refuser », puis « Passer aux câbles à angle » s'il sert.
type Responses = ([Response; 3], Option<Response>);

/// Le bandeau, mesuré avant de se poser : le plan se cadre au-dessus.
struct Band {
    text: Arc<Galley>,
    said: String,
    /// La largeur des boutons. `None` : ils sont sous le texte, à parts égales.
    beside: Option<[f32; 3]>,
    /// La largeur de « Passer aux câbles à angle », s'il sert. Sous le texte, il a sa propre rangée.
    angled: Option<f32>,
    size: Vec2,
}

/// « Garder », « Voir avant » et « Refuser ». Le clavier commence par le premier, et Tab va aux deux autres.
fn buttons<'a>(ui: &Ui, is_before: bool, is_wide: bool) -> [Button<'a>; 3] {
    let keep = Button::text(tidy::KEEP, Look::Primary).dashes();
    let turn = if is_wide { Look::Bare } else { Look::Framed };
    let turn = Button::text(tidy::BEFORE, turn).held(is_before);
    let refuse = Button::text(tidy::REFUSE, Look::Framed);
    let (keep, refuse) = if is_wide {
        let [escape, enter] = tidy::KEYS;
        (keep.boxed_key(enter), refuse.boxed_key(escape))
    } else {
        (keep, refuse)
    };
    // Grisé, il garde sa largeur : rien ne bouge quand on regarde l'ancien plan.
    let keep = if is_before {
        keep.because(ui, tidy::KEEP_LATER)
    } else {
        keep
    };
    [keep, turn, refuse]
}

/// « Passer aux câbles à angle ».
fn angled(is_wide: bool) -> Button<'static> {
    Button::text(tidy::ANGLED, if is_wide { Look::Bare } else { Look::Framed })
}

impl Band {
    fn new(ui: &Ui, shown: &Shown) -> Self {
        let room = ui.max_rect().width() - 2.0 * EDGE;
        let pad = 2.0 * ISLAND_PAD;
        let (start, said) = shown.preview.said(shown.is_before);
        let whole = format!("{start} {said}");
        // D'après le texte de l'aperçu : le bandeau ne change pas de forme quand on regarde l'ancien plan.
        let (first, longest) = shown.preview.said(false);
        let longest = lay(ui, first, &longest, f32::INFINITY).size();
        // La même largeur, que « Garder » soit grisé ou non.
        let widths = buttons(ui, false, true).map(|button| button.needs(ui));
        let more = shown.preview.angled().map(|_| angled(true).needs(ui));
        let taken = 2.0 * SIDE + 1.0 + widths.iter().sum::<f32>() + 2.0 * GAP + SIDE;
        let taken = taken + more.map_or(0.0, |width| width + GAP);
        let needed = pad + longest.x + taken;
        if ui.max_rect().width() >= MEDIUM && needed <= room {
            return Self {
                text: lay(ui, start, &said, f32::INFINITY),
                said: whole,
                beside: Some(widths),
                angled: more,
                size: vec2(needed.ceil(), HEIGHT + pad),
            };
        }
        let width = room.min(MEDIUM);
        let inner = width - pad - 2.0 * (SIDE - ISLAND_PAD);
        let (text, first) = (
            lay(ui, start, &said, inner),
            lay(ui, first, &shown.preview.said(false).1, inner),
        );
        let height = first.size().y.max(text.size().y).ceil();
        Self {
            text,
            said: whole,
            beside: None,
            angled: more,
            size: vec2(
                width,
                SIDE + height + more.map_or(0.0, |_| GAP + HEIGHT) + GAP + HEIGHT + SIDE,
            ),
        }
    }

    fn size(&self) -> Vec2 {
        self.size
    }

    fn insets(&self, ui: &Ui) -> Insets {
        insets(&Bars::new(ui), self)
    }

    /// Écrit le texte et pose les boutons dans cette place.
    fn fill(self, ui: &mut Ui, palette: &Palette, rect: Rect, is_before: bool) -> Responses {
        let (text, places, more) = match self.beside {
            Some([keep, turn, refuse]) => {
                let row = rect.shrink(ISLAND_PAD);
                let mut right = row.right();
                let mut next = |width: f32| {
                    let place = Rect::from_min_max(pos2(right - width, row.top()), pos2(right, row.bottom()));
                    right = place.left() - GAP;
                    place
                };
                let keep = next(keep);
                let refuse = next(refuse);
                let turn = next(turn);
                let more = self.angled.map(next);
                let line = more.unwrap_or(turn).left() - SIDE;
                let span = egui::Rangef::new(row.top() + 2.0, row.bottom() - 2.0);
                ui.painter().vline(line, span, Stroke::new(1.0, palette.rule));
                let text = row.with_min_x(row.left() + SIDE).with_max_x(line - SIDE);
                (text, [keep, turn, refuse], more)
            }
            None => {
                let inner = rect.shrink(SIDE);
                let top = inner.bottom() - HEIGHT;
                let width = (inner.width() - 2.0 * GAP) / 3.0;
                let place = |rank: f32| {
                    let left = inner.left() + rank * (width + GAP);
                    Rect::from_min_size(pos2(left, top), vec2(width, HEIGHT))
                };
                let row = Rect::from_min_size(
                    pos2(inner.left(), top - GAP - HEIGHT),
                    vec2(inner.width(), HEIGHT),
                );
                let more = self.angled.map(|_| row);
                let text = inner.with_max_y(more.map_or(top, |more| more.top()) - GAP);
                (text, [place(2.0), place(0.0), place(1.0)], more)
            }
        };
        let label = ui.interact(text, ui.scope_id().with("texte"), Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &self.said));
        write(ui, self.text, text, palette.ink);
        let is_wide = self.beside.is_some();
        let buttons = buttons(ui, is_before, is_wide);
        let mut put = |(button, place): (Button, Rect)| {
            let mut own = ui.new_child(UiBuilder::new().max_rect(place));
            button.width(place.width()).show(&mut own, palette)
        };
        let mut shown = buttons.into_iter().zip(places).map(&mut put);
        // Trois boutons, trois places.
        let three = std::array::from_fn(|_| shown.next().unwrap_or_else(|| label.clone()));
        (three, more.map(|place| put((angled(is_wide), place))))
    }
}

/// Ce que l'en-tête, le pied et le bandeau couvrent du plan.
fn insets(bars: &Bars, band: &Band) -> Insets {
    Insets {
        bottom: f64::from(FOOTER + band.size().y + 2.0 * EDGE),
        ..bars.insets()
    }
}

/// Ce que l'aperçu ajoute au plan, à cette vue.
struct Marks {
    corner: Pos2,
    rect: Rect,
    zoom: f32,
    view: kyf_scene::View,
    second: Color32,
    ink: Color32,
    ground: Color32,
}

impl Marks {
    fn new(rect: Rect, session: &Session, palette: &Palette) -> Self {
        let view = session.view();
        let color = |token| theme::color(palette.scene, token);
        Self {
            corner: rect.min,
            rect,
            zoom: view.zoom as f32,
            view,
            second: palette.second,
            ink: color(Token::Text),
            ground: color(Token::Plan),
        }
    }

    fn at(&self, place: Position) -> Pos2 {
        let at = self.view.to_screen(Point::new(place.x, place.y));
        self.corner + vec2(at.x as f32, at.y as f32)
    }

    /// Le cadre d'une ancienne place.
    fn frame(&self, place: Position) -> Rect {
        Rect::from_center_size(self.at(place), PLACE * self.zoom)
    }

    /// Les anciennes places qui se voient.
    fn places(&self, moves: &[Move]) -> Vec<Shape> {
        let side = PLACE.y * self.zoom;
        if side < SEEN {
            return Vec::new();
        }
        let frames = moves.iter().map(|own| self.frame(own.from));
        let frames: Vec<Rect> = frames.filter(|frame| frame.intersects(self.rect)).collect();
        if side < DASHED.0 || frames.len() > DASHED.1 {
            let line = Stroke::new(1.0, self.second.lerp_to_gamma(self.ground, 0.4));
            let frames = frames.into_iter();
            return frames
                .map(|frame| Shape::rect_stroke(frame, 2, line, StrokeKind::Middle))
                .collect();
        }
        let line = Stroke::new(LINE, self.second);
        frames.into_iter().flat_map(|frame| dashed(frame, line)).collect()
    }

    /// Celui que montre le pointeur : l'équipement, ou son ancienne place.
    fn looked<'a>(&self, preview: &'a Preview, at: Pos2) -> Option<&'a Move> {
        // Au moins de quoi viser, même très loin.
        let most = (device_side(DeviceSize::Normal) as f32 * self.zoom / 2.0).max(8.0);
        let is_on = |place: Position| {
            let by = self.at(place) - at;
            by.x.abs() <= most && by.y.abs() <= most
        };
        let moves = preview.moves();
        let own = moves.iter().find(|own| is_on(own.to));
        own.or_else(|| moves.iter().find(|own| is_on(own.from)))
    }

    /// D'où vient cet équipement : son ancienne place, et une flèche jusqu'à lui.
    fn journey(&self, own: &Move) -> Vec<Shape> {
        let (from, to) = (self.frame(own.from), self.frame(own.to));
        let halo = Stroke::new(LOOKED + 2.0 * HALO, self.ground);
        let line = Stroke::new(LOOKED, self.ink);
        let mut shapes = vec![Shape::rect_stroke(from, 2, halo, StrokeKind::Middle)];
        shapes.extend(dashed(from, line));
        let way = to.center() - from.center();
        let (start, end) = (leaves(from, way), leaves(to, -way));
        // Trop près l'un de l'autre, il n'y a pas la place d'une flèche.
        if from.expand(4.0).intersects(to) || (end - start).length() < 10.0 {
            return shapes;
        }
        let unit = way.normalized();
        let side = vec2(-unit.y, unit.x);
        let (back, half) = (end - unit * 11.0, side * 5.5);
        let head = |more: f32, color: Color32| {
            let points = vec![
                end + unit * more,
                back + half + (side - unit) * more,
                back - half - (side + unit) * more,
            ];
            Shape::convex_polygon(points, color, Stroke::NONE)
        };
        shapes.extend([
            Shape::line_segment([start, back], halo),
            head(HALO, self.ground),
            Shape::line_segment([start, back], line),
            head(0.0, self.ink),
        ]);
        shapes
    }

    /// La place du cadenas d'un équipement qui reste là : à son coin, à droite. Le signe d'un statut y est déjà : il passe alors à gauche,
    /// et hors du cadre en tirets, qui fait tout le tour. `None` de trop loin.
    fn lock_place(&self, own: &Fixed) -> Option<Rect> {
        let half = own.side as f32 * self.zoom / 2.0;
        if 2.0 * half < FROM {
            return None;
        }
        let side = Vec2::splat(if half < LOCK.1 { LOCK.1 } else { LOCK.0 });
        let corner = |x: f32| Rect::from_center_size(self.at(own.at) + vec2(x, -half + 2.0), side);
        let icon = kyf_scene::Rect::square(Point::new(own.at.x, own.at.y), own.side);
        let sign = own.mark.and_then(|mark| self.view.mark(&mark, &icon)?.bounds());
        let Some(sign) = sign else {
            return Some(corner(half + 2.0));
        };
        let left = corner(-half - 2.0);
        let sign = Rect::from_min_max(
            self.corner + vec2(sign.min.x as f32, sign.min.y as f32),
            self.corner + vec2(sign.max.x as f32, sign.max.y as f32),
        );
        let out = (left.right() - sign.left()).max(0.0);
        Some(if left.intersects(sign) {
            left.translate(vec2(-out - 1.0, 0.0))
        } else {
            left
        })
    }

    /// Le cadenas d'un équipement qui reste en place.
    fn lock(&self, painter: &egui::Painter, own: &Fixed, palette: &Palette) {
        let place = self.lock_place(own);
        let Some(place) = place.filter(|place| self.rect.contains(place.center())) else {
            return;
        };
        let (center, side) = (place.center(), place.width());
        let line = Stroke::new(1.0, palette.border);
        painter.rect(place, 2, palette.field, line, StrokeKind::Inside);
        Glyph::Lock.paint_in(painter, center, side * 0.65, palette.ink);
    }
}

/// Un cadre en tirets.
fn dashed(frame: Rect, line: Stroke) -> Vec<Shape> {
    let corners = [
        frame.left_top(),
        frame.right_top(),
        frame.right_bottom(),
        frame.left_bottom(),
        frame.left_top(),
    ];
    let (dash, gap) = if frame.height() < 24.0 { SHORT } else { DASH };
    Shape::dashed_line(&corners, line, dash, gap)
}

/// Où l'on sort de ce cadre, de son milieu vers là-bas.
fn leaves(frame: Rect, way: Vec2) -> Pos2 {
    let half = frame.size() / 2.0 + Vec2::splat(4.0);
    let share = (half.x / way.x.abs()).min(half.y / way.y.abs()).min(1.0);
    frame.center() + way * if share.is_finite() { share } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::model::{Device, DeviceDetails, ObjectId, Status};

    /// Le cadenas et le signe d'un statut vont tous deux au coin d'un équipement : ils ne se couvrent pas.
    #[test]
    fn le_cadenas_laisse_lire_le_statut() {
        let palette = Palette::of(egui::Theme::Light);
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(900.0, 700.0));
        for status in [Status::Active, Status::Planned, Status::Maintenance, Status::Down] {
            for size in [DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large] {
                let at = Position { x: 0.0, y: 0.0 };
                let mut device = Device::new(ObjectId::new("a"), "switch", "SW", at);
                device.size = size;
                device.details = Some(Arc::new(DeviceDetails {
                    status,
                    ..DeviceDetails::default()
                }));
                let own = Fixed {
                    at,
                    side: device_side(size),
                    mark: kyf_app::device_mark(&device),
                };
                for zoom in [0.5, 1.0, 2.0, 4.0] {
                    let mut session = Session::new(kyf_app::model::Document::default());
                    session.set_view(kyf_scene::View {
                        origin: Point::new(-100.0, -100.0),
                        zoom,
                    });
                    let marks = Marks::new(rect, &session, &palette);
                    let lock = marks.lock_place(&own).unwrap();
                    let icon = kyf_scene::Rect::square(Point::default(), own.side);
                    let Some(mark) = own.mark else {
                        assert_eq!(status, Status::Active);
                        assert!(lock.center().x > marks.at(at).x);
                        continue;
                    };
                    let sign = marks.view.mark(&mark, &icon).unwrap().bounds().unwrap();
                    let sign = Rect::from_min_max(
                        marks.corner + vec2(sign.min.x as f32, sign.min.y as f32),
                        marks.corner + vec2(sign.max.x as f32, sign.max.y as f32),
                    );
                    assert!(
                        !lock.intersects(sign),
                        "{status:?}, {size:?}, {zoom} : {lock:?} {sign:?}"
                    );
                }
            }
        }
    }
}
