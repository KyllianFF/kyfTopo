//! « Présenter » (planche 2P) : le plan seul, en plein écran, et une barre qui s'efface. Les pages et ce qu'on y cache sont dans
//! [`kyf_app::presenting`]. Rien ici ne modifie le schéma ni n'écoute les touches qui le feraient.

use crate::bar::EDGE;
use crate::canvas::stage::Stage;
use crate::drawings::Drawings;
use crate::legend::{Panel, WIDTH as LEGEND};
use crate::theme::{Palette, RADIUS_PANEL, TEXT, regular, strong};
use crate::widgets::{
    Button, GAP, Glyph, HEIGHT, ISLAND_PAD, Look, announce, bound, panel_frame, rule, strip, written,
};
use crate::worker::Wake;
use crate::{band, widgets};
use eframe::egui::{
    self, Align, Color32, Context, CursorIcon, Event, EventFilter, Id, Key, Order, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use kyf_app::files::Work;
use kyf_app::presenting::{Deck, Lost, Sheet, Step, Ticket, texts};
use kyf_app::session::{Insets, Session};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

/// Hauteur de la barre, cadre compris.
const BAR: f32 = HEIGHT + 2.0 * ISLAND_PAD;
/// Ce qu'on laisse en bas pour elle quand on cadre le plan : la barre, et sa marge de chaque côté.
const BELOW: f32 = BAR + 2.0 * EDGE;
/// Sous cette largeur, la barre se serre.
const NARROW: f32 = 860.0;
/// La place du nom de la page, au plus : d'habitude, puis dans une barre serrée.
const NAME: (f32, f32) = (160.0, 90.0);
/// Entre le nom et le rang, et de chaque côté des deux.
const NAME_PAD: (f32, f32) = (5.0, 8.0);
/// La place du pourcentage.
const PERCENT: f32 = 50.0;
/// Temps sans mouvement avant que la barre et le pointeur s'effacent, en secondes.
const REST: f64 = 3.0;
/// Temps que reste le nom d'une page qui arrive, puis une phrase.
const STAYS: (f64, f64) = (1.0, 5.0);
/// Marges d'une phrase, et ce qui la sépare de la barre ou d'une autre.
const TOAST_PAD: Vec2 = vec2(12.0, 8.0);
const TOAST_GAP: f32 = 8.0;
/// Le VLAN suivi : hauteur de son cadre, et marges autour de la pastille.
const PILL: (f32, f32, f32) = (36.0, 8.0, 12.0);

/// Un calcul en route.
struct Run {
    ticket: Ticket,
    result: Receiver<Option<Sheet>>,
}

/// Une phrase qui passe.
struct Toast {
    strong: String,
    text: String,
    /// Le moment où elle s'en va.
    until: f64,
}

/// La présentation en cours.
pub struct Presenting {
    work: Work,
    deck: Deck,
    run: Option<Run>,
    stage: Stage,
    legend: Panel,
    /// Ce que l'on voit est « Tout voir » : il suit la fenêtre et la légende.
    is_whole: bool,
    /// La taille et les bords du dernier cadrage.
    framed: Option<(Vec2, Insets)>,
    /// Le dernier mouvement du pointeur ou du clavier.
    moved_at: f64,
    pointer: Option<Pos2>,
    /// Où est la barre, et si le clavier y est, ou dans la légende, d'après la dernière image.
    bar: Rect,
    is_in_bar: bool,
    is_in_legend: bool,
    /// Le bouton de la légende prend le clavier : elle vient de se fermer alors qu'elle l'avait.
    takes: bool,
    page: Option<Toast>,
    phrase: Option<Toast>,
    is_warned: bool,
}

impl Presenting {
    /// Présente ce schéma, à partir de la page que l'on regarde.
    pub fn new(ctx: &Context, work: Work, session: &Session) -> Self {
        let (now, pointer) = ctx.input(|input| (input.time, input.pointer.latest_pos()));
        Self {
            work,
            deck: Deck::new(session),
            run: None,
            stage: Stage::default(),
            legend: Panel::default(),
            is_whole: true,
            framed: None,
            moved_at: now,
            pointer,
            bar: Rect::NOTHING,
            is_in_bar: false,
            is_in_legend: false,
            takes: false,
            page: None,
            phrase: None,
            is_warned: false,
        }
    }

    /// Le travail que l'on présente.
    pub fn work(&self) -> Work {
        self.work
    }

    /// Les pages, et celle qui se voit.
    pub fn deck(&self) -> &Deck {
        &self.deck
    }

    /// Vrai si aucune page ne se calcule plus.
    pub fn is_settled(&self) -> bool {
        self.run.is_none() && self.deck.is_settled()
    }

    /// Le schéma ouvert a pu être relu pendant ce temps.
    pub fn follow(&mut self, session: &Session) {
        self.deck.follow(session);
    }

    /// Le fichier a changé ailleurs : le dire une fois. La question, elle, attend la sortie.
    pub fn warn(&mut self, ctx: &Context, is_changed: bool) {
        if std::mem::replace(&mut self.is_warned, is_changed) || !is_changed {
            return;
        }
        let (strong, text) = texts::CONFLICT;
        self.say(ctx, strong, text);
    }

    fn say(&mut self, ctx: &Context, strong: &str, text: &str) {
        self.phrase = Some(Toast {
            strong: strong.to_owned(),
            text: text.to_owned(),
            until: ctx.input(|input| input.time) + STAYS.1,
        });
    }

    /// Reçoit la page calculée sur un autre fil, lance la suivante, et montre celle que l'on attend si elle est prête.
    fn compute(&mut self, ctx: &Context) {
        if let Some(run) = &self.run {
            let (ticket, sheet) = match run.result.try_recv() {
                Ok(sheet) => (run.ticket, sheet),
                Err(TryRecvError::Disconnected) => (run.ticket, None),
                Err(TryRecvError::Empty) => return self.turn(ctx),
            };
            self.run = None;
            match self.deck.receive(ticket, sheet) {
                Some(Lost::Mask) => self.say(ctx, texts::NOT_MASKED, ""),
                Some(Lost::Page) => self.say(ctx, texts::NOT_SHOWN, ""),
                None => {}
            }
        }
        self.turn(ctx);
        let Some(draft) = self.deck.draft() else { return };
        let ticket = draft.ticket();
        let (sender, result) = channel();
        let ctx = ctx.clone();
        let work = move || {
            // Lâché en dernier : la fenêtre se réveille quand la page est là, ou ne viendra plus.
            let _wake = Wake(ctx);
            // Plus personne n'écoute si l'on a quitté.
            let _ = sender.send(draft.compute());
        };
        let is_gone = thread::Builder::new()
            .name("présentation".to_owned())
            .spawn(work)
            .is_err();
        if is_gone {
            self.deck.receive(ticket, None);
        } else {
            self.run = Some(Run { ticket, result });
        }
    }

    fn turn(&mut self, ctx: &Context) {
        let Some(turn) = self.deck.turn() else { return };
        self.stage.leave();
        ctx.request_repaint();
        // Masquer garde la vue que l'on a choisie. Un schéma relu aussi, tant qu'un équipement s'y voit ; « Tout voir » le cadre toujours.
        if turn.is_other_page || turn.is_other_schema && (self.is_whole || !self.sees_a_device()) {
            (self.is_whole, self.framed) = (true, None);
        }
        let until = if turn.is_other_page {
            Some(ctx.input(|input| input.time) + STAYS.0)
        } else {
            self.page.as_ref().map(|toast| toast.until)
        };
        // Le nom qui passe encore suit aussi ce qui change : il peut contenir une adresse, que l'on vient de masquer.
        self.page = until.map(|until| Toast {
            strong: self.deck.name(),
            text: texts::rank(self.deck.page(), self.deck.count()),
            until,
        });
    }

    /// Vrai si le milieu d'un équipement se voit, hors des marges, de la légende et de la barre.
    fn sees_a_device(&self) -> bool {
        let Some((size, insets)) = self.framed else {
            return false;
        };
        let (right, bottom) = (
            f64::from(size.x) - insets.right,
            f64::from(size.y) - insets.bottom,
        );
        let session = self.deck.session();
        let mut places = session.sheet().devices().iter();
        places.any(|device| {
            let place = session.place(&device.id).map(|place| place.center());
            place.is_some_and(|at| {
                (insets.left..=right).contains(&at.x) && (insets.top..=bottom).contains(&at.y)
            })
        })
    }

    /// Une image. Vrai si l'on quitte.
    pub fn show(&mut self, ui: &Ui, palette: &Palette, drawings: &mut Drawings) -> bool {
        let ctx = ui.ctx();
        let mut quits = self.keys(ctx);
        self.compute(ctx);
        let all = ui.max_rect();
        self.frame(all.size());
        let devices = self.deck.session().sheet().devices();
        drawings.learn(devices.iter().map(|device| &*device.kind));
        let seen = self.stage.show(ui, all, self.deck.session_mut(), drawings);
        if seen.has_moved {
            self.is_whole = false;
        }
        if let Some(page) = seen.page {
            self.deck.go_to(page);
            ctx.request_repaint();
        }
        let bottom = all.height() - BELOW;
        self.legend.show(ui, palette, self.deck.session(), EDGE, bottom);
        self.vlan(ui, palette, all);
        let share = self.presence(ui);
        if share > 0.0 {
            quits |= self.bar(ui, palette, all, share);
        } else {
            self.bar = Rect::NOTHING;
        }
        self.toasts(ui, palette, all);
        let (name, page, count) = (self.deck.name(), self.deck.page(), self.deck.count());
        announce(ui, "page présentée", all.min, &texts::spoken(&name, page, count));
        self.hold_keyboard(ui);
        quits
    }

    /// Les touches de la présentation : il n'y en a pas d'autres. Vrai si l'on quitte.
    fn keys(&mut self, ctx: &Context) -> bool {
        let mut quits = false;
        for event in ctx.input(|input| input.events.clone()) {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if key == Key::Escape && !repeat {
                if self.is_in_legend && self.legend.is_on() {
                    self.turn_legend();
                    self.takes = true;
                } else {
                    quits = true;
                }
            }
            if !modifiers.is_none() {
                continue;
            }
            // Dans la légende, ces deux-là la font défiler.
            let step = match key {
                Key::ArrowRight => Some(Step::Next),
                Key::ArrowLeft => Some(Step::Previous),
                Key::PageDown if !self.is_in_legend => Some(Step::Next),
                Key::PageUp if !self.is_in_legend => Some(Step::Previous),
                Key::Home => Some(Step::First),
                Key::End => Some(Step::Last),
                _ => None,
            };
            if let Some(step) = step {
                self.deck.step(step);
            }
            if key == Key::L && !repeat {
                self.turn_legend();
            }
        }
        quits
    }

    /// Elle s'ouvre toujours dépliée, même dans une petite fenêtre : c'est elle que l'on a demandée, et rien d'autre ne se fait ici.
    fn turn_legend(&mut self) {
        let is_on = !self.legend.is_on();
        self.legend.turn(is_on, f32::INFINITY);
    }

    /// Cadre tout le plan, tant que personne n'a changé la vue. Sinon, une autre taille garde le point au centre.
    fn frame(&mut self, size: Vec2) {
        // Réduite dans la barre des tâches, une fenêtre n'a plus de taille.
        if size.x <= 1.0 || size.y <= 1.0 {
            return;
        }
        let beside = self.legend.takes(size.x, 0.0) > 0.0;
        let insets = Insets {
            left: f64::from(if beside { LEGEND + 2.0 * EDGE } else { 2.0 * EDGE }),
            right: f64::from(2.0 * EDGE),
            top: f64::from(2.0 * EDGE),
            bottom: f64::from(BELOW),
        };
        let now = Some((size, insets));
        if self.framed == now {
            return;
        }
        let (width, height) = (f64::from(size.x), f64::from(size.y));
        let (is_whole, session) = (self.is_whole, self.deck.session_mut());
        if is_whole {
            session.resize(width, height);
            session.fit(insets);
        } else {
            session.reframe(width, height, insets, false);
        }
        self.framed = now;
    }

    /// La part visible de la barre. Elle s'efface avec le pointeur après un temps sans mouvement ; jamais sous le pointeur ou le clavier,
    /// ni quand un lecteur d'écran la lit.
    fn presence(&mut self, ui: &Ui) -> f32 {
        let ctx = ui.ctx();
        let (now, pointer, is_used) = ctx.input(|input| {
            let is_used = |event: &Event| {
                matches!(
                    event,
                    Event::Key { pressed: true, .. }
                        | Event::PointerButton { .. }
                        | Event::MouseWheel { .. }
                        | Event::Zoom(_)
                        | Event::Touch { .. }
                )
            };
            let is_used = input.events.iter().any(is_used);
            (input.time, input.pointer.latest_pos(), is_used)
        });
        // Windows redit parfois la même place sans que personne ne bouge.
        if std::mem::replace(&mut self.pointer, pointer) != pointer && pointer.is_some() || is_used {
            self.moved_at = now;
        }
        let is_read = ctx
            .accesskit_node_builder(ui.scope_id().with("scène"), |_| ())
            .is_some();
        let is_under = pointer.is_some_and(|pointer| self.bar.contains(pointer));
        let left = self.moved_at + REST - now;
        let is_held = is_read || is_under || self.is_in_bar;
        let stays = is_held || left > 0.0;
        if !stays {
            ui.ctx().set_cursor_icon(CursorIcon::None);
        } else if !is_held {
            ctx.request_repaint_after_secs(left as f32);
        }
        // Sans animations, la durée est nulle : elle paraît et disparaît d'un coup.
        ctx.animate_bool(Id::unique("barre de présentation"), stays)
    }

    fn bar(&mut self, ui: &Ui, palette: &Palette, all: Rect, share: f32) -> bool {
        let is_narrow = all.width() < NARROW;
        let (page, count) = (self.deck.page(), self.deck.count());
        let (name, rank) = (self.deck.name(), texts::short_rank(page, count));
        let most = if is_narrow { NAME.1 } else { NAME.0 };
        let label = Name::new(ui, &name, &rank, most);
        let zoom = format!("{:.0}\u{a0}%", self.deck.session().view().zoom * 100.0);
        let (is_on, is_masked) = (self.legend.is_on(), self.deck.is_masked());

        let back = Button::glyph(texts::PREVIOUS, Glyph::Back).enabled(self.deck.has(Step::Previous));
        let next = Button::glyph(texts::NEXT, Glyph::Next).enabled(self.deck.has(Step::Next));
        let fit = Button::glyph("Tout voir", Glyph::Fit);
        let (legend, mask, quit) = if is_narrow {
            (
                Button::glyph(texts::LEGEND, Glyph::List).tip(texts::LEGEND_TIP),
                Button::glyph(texts::MASK, Glyph::EyeOff),
                Button::text(texts::QUIT, Look::Bare).tip(texts::QUIT_TIP),
            )
        } else {
            (
                Button::text(texts::LEGEND, Look::Bare).key("L"),
                Button::text(texts::MASK, Look::Bare).with(Glyph::EyeOff),
                Button::text(texts::QUIT, Look::Bare).key(texts::QUIT_KEY),
            )
        };
        let out = Button::glyph("Zoom arrière", Glyph::ZoomOut);
        let closer = Button::glyph("Zoom avant", Glyph::ZoomIn);

        let mut pieces = Vec::new();
        if count > 1 {
            pieces.extend([
                Piece::Press(back, Does::Step(Step::Previous)),
                Piece::Name(label),
                Piece::Press(next, Does::Step(Step::Next)),
                Piece::Rule,
            ]);
        }
        if !is_narrow {
            pieces.extend([
                Piece::Press(out, Does::Zoom(false)),
                Piece::Percent(zoom),
                Piece::Press(closer, Does::Zoom(true)),
            ]);
        }
        pieces.push(Piece::Press(fit, Does::Fit));
        pieces.push(Piece::Rule);
        pieces.push(Piece::Press(legend.held(is_on), Does::Legend));
        pieces.push(Piece::Press(mask.held(is_masked), Does::Mask));
        pieces.push(Piece::Rule);
        pieces.push(Piece::Press(quit, Does::Quit));

        let width = pieces.iter().map(|piece| piece.needs(ui) + GAP).sum::<f32>() - GAP + 2.0 * ISLAND_PAD;
        let corner = pos2((all.center().x - width / 2.0).round(), all.bottom() - EDGE - BAR);
        self.bar = Rect::from_min_size(corner, vec2(width, BAR));
        let takes = std::mem::take(&mut self.takes);
        let mut asked = None;
        egui::Area::new(Id::unique(texts::BAR))
            .accessible_name(texts::BAR)
            .role(Role::Group)
            .fixed_pos(corner)
            .constrain(false)
            .order(Order::Foreground)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                ui.set_opacity(share);
                panel_frame(palette).show(ui, |ui| {
                    strip(ui, |ui| {
                        for piece in pieces {
                            let Piece::Press(button, does) = piece else {
                                piece.show(ui, palette);
                                continue;
                            };
                            let button = button.show(ui, palette);
                            if button.clicked() {
                                asked = Some(does);
                            }
                            if takes && matches!(does, Does::Legend) {
                                button.request_focus();
                            }
                        }
                    });
                });
                bound(ui);
            });
        let Some(does) = asked else { return false };
        ui.ctx().request_repaint();
        match does {
            Does::Step(step) => self.deck.step(step),
            Does::Zoom(closer) => {
                self.deck.session_mut().zoom_step(closer);
                self.is_whole = false;
            }
            Does::Fit => (self.is_whole, self.framed) = (true, None),
            Does::Legend => self.turn_legend(),
            Does::Mask => self.deck.mask(!is_masked),
            Does::Quit => return true,
        }
        false
    }

    /// Le VLAN suivi, en haut à gauche, à côté de la légende si elle est là.
    fn vlan(&self, ui: &Ui, palette: &Palette, all: Rect) {
        band::say(ui, self.deck.session());
        let Some(own) = self.deck.session().following() else {
            return;
        };
        let left = if self.legend.is_on() {
            LEGEND + 2.0 * EDGE
        } else {
            EDGE
        };
        let corner = all.min + vec2(left, EDGE);
        let name = own.vlan.shown_name();
        let lay = |text: &str| {
            let text = text.to_owned();
            ui.painter().layout_no_wrap(text, strong(TEXT), palette.ink)
        };
        let named = lay(name).size().x.ceil() + 1.0;
        let (height, pad, end) = PILL;
        let middle = corner.y + height / 2.0;
        // La pastille se peint sur son cadre, dont la largeur dépend d'elle.
        let pill = band::pill_width(ui, &own.vlan);
        let room = (all.right() - EDGE - corner.x - pad - pill - pad - end).max(0.0);
        let width = pad + pill + pad + named.min(room) + end;
        let place = Rect::from_min_size(corner, vec2(width, height));
        ui.painter().rect(
            place,
            RADIUS_PANEL,
            palette.surface,
            Stroke::new(1.0, palette.outline),
            StrokeKind::Inside,
        );
        let after = band::pill(ui, palette, pos2(corner.x + pad, middle), &own.vlan).right() + pad;
        let at = pos2(after, corner.y);
        written(
            ui,
            name,
            strong(TEXT),
            palette.ink,
            at,
            vec2(named.min(room), height),
        );
    }

    /// Les phrases qui passent, au-dessus de la barre, la plus importante en bas.
    fn toasts(&mut self, ui: &Ui, palette: &Palette, all: Rect) {
        let ctx = ui.ctx();
        let now = ctx.input(|input| input.time);
        let mut bottom = all.bottom() - EDGE - BAR - TOAST_GAP;
        for toast in [&mut self.phrase, &mut self.page] {
            toast.take_if(|toast| toast.until <= now);
            let Some(toast) = toast else { continue };
            ctx.request_repaint_after_secs((toast.until - now) as f32);
            bottom = toast.show(ui, palette, all, bottom) - TOAST_GAP;
        }
        let said = self
            .phrase
            .as_ref()
            .map(|own| format!("{} {}", own.strong, own.text));
        let said = said.unwrap_or_default();
        announce(ui, "phrase de la présentation", all.min, said.trim());
    }

    /// Où est le clavier. Les flèches changent de page même sur un bouton, et Échap ne fait que ce que dit la barre.
    fn hold_keyboard(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        let focused = ctx.memory(|memory| memory.focused());
        let place = focused.and_then(|id| Some((id, ctx.read_response(id)?.rect.center())));
        let at = place.map(|(_, at)| at);
        self.is_in_bar = at.is_some_and(|at| self.bar.contains(at));
        let legend = self.legend.is_on().then(|| Panel::place(ui)).flatten();
        self.is_in_legend = !self.is_in_bar && legend.zip(at).is_some_and(|(legend, at)| legend.contains(at));
        if let Some((id, _)) = place {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
                ..EventFilter::default()
            };
            ctx.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
    }
}

/// Ce que fait un bouton de la barre.
#[derive(Clone, Copy)]
enum Does {
    Step(Step),
    Zoom(bool),
    Fit,
    Legend,
    Mask,
    Quit,
}

/// Un morceau de la barre.
enum Piece<'a> {
    Press(Button<'a>, Does),
    Name(Name<'a>),
    Percent(String),
    Rule,
}

impl Piece<'_> {
    fn needs(&self, ui: &Ui) -> f32 {
        match self {
            Self::Press(button, _) => button.needs(ui),
            Self::Name(name) => name.width(),
            Self::Percent(_) => PERCENT,
            Self::Rule => widgets::RULE,
        }
    }

    fn show(self, ui: &mut Ui, palette: &Palette) {
        match self {
            Self::Press(button, _) => _ = button.show(ui, palette),
            Self::Name(name) => name.show(ui, palette),
            Self::Percent(text) => {
                let (place, label) = ui.allocate_exact_size(vec2(PERCENT, HEIGHT), Sense::hover());
                label.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("Zoom, {text}")));
                let font = regular(TEXT);
                let middle = egui::Align2::CENTER_CENTER;
                ui.painter()
                    .text(place.center(), middle, &text, font, palette.ink);
            }
            Self::Rule => rule(ui, palette),
        }
    }
}

/// Le nom de la page et son rang.
struct Name<'a> {
    name: &'a str,
    rank: &'a str,
    /// Leurs largeurs.
    sizes: (f32, f32),
}

impl<'a> Name<'a> {
    fn new(ui: &Ui, name: &'a str, rank: &'a str, most: f32) -> Self {
        let wide = |text: &str| {
            let text = text.to_owned();
            let galley = ui
                .painter()
                .layout_no_wrap(text, regular(TEXT), Color32::PLACEHOLDER);
            galley.size().x.ceil() + 1.0
        };
        Self {
            name,
            rank,
            sizes: (wide(name).min(most), wide(rank)),
        }
    }

    fn width(&self) -> f32 {
        self.sizes.0 + NAME_PAD.0 + self.sizes.1 + 2.0 * NAME_PAD.1
    }

    fn show(self, ui: &mut Ui, palette: &Palette) {
        let (place, label) = ui.allocate_exact_size(vec2(self.width(), HEIGHT), Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{}, {}", self.name, self.rank)));
        let mut at = place.min + vec2(NAME_PAD.1, 0.0);
        for (text, width, color) in [
            (self.name, self.sizes.0, palette.ink),
            (self.rank, self.sizes.1, palette.second),
        ] {
            written(ui, text, regular(TEXT), color, at, vec2(width, HEIGHT));
            at.x += width + NAME_PAD.0;
        }
        label.on_hover_text(self.name);
    }
}

impl Toast {
    /// La pose au milieu, son bas à `bottom`. Rend son haut. Trop longue pour la fenêtre, elle va à la ligne.
    fn show(&self, ui: &Ui, palette: &Palette, all: Rect, bottom: f32) -> f32 {
        let mut job = LayoutJob::default();
        job.wrap.max_width = all.width() - 2.0 * (EDGE + TOAST_PAD.x);
        job.halign = Align::Min;
        for (text, font, color, before) in [
            (&self.strong, strong(TEXT), palette.ink, 0.0),
            (&self.text, regular(TEXT), palette.second, 6.0),
        ] {
            if !text.is_empty() {
                job.append(text, before, TextFormat::simple(font, color));
            }
        }
        let galley = ui.painter().layout_job(job);
        let size = galley.size() + 2.0 * TOAST_PAD;
        let corner = pos2((all.center().x - size.x / 2.0).round(), (bottom - size.y).round());
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::unique("phrases présentées"),
        ));
        painter.rect(
            Rect::from_min_size(corner, size),
            RADIUS_PANEL,
            palette.surface,
            Stroke::new(1.0, palette.outline),
            StrokeKind::Inside,
        );
        painter.galley(corner + TOAST_PAD, galley, palette.ink);
        corner.y
    }
}
