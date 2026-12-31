//! L'application : les schémas ouverts, le plan, ses barres, et le panneau « Mesures ».

use crate::bar::{Ask, BETWEEN, Bars, EDGE, State};
use crate::canvas::{Around, Canvas};
use crate::closing::Closing;
use crate::drawings::Drawings;
use crate::input;
use crate::menu::Menu;
use crate::meter::{Meter, Outcome, decimal};
use crate::notice::Notices;
use crate::search::Search;
use crate::theme::{self, Palette, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Look, island};
use crate::worker::Worker;
use eframe::egui::{
    self, Align2, Color32, Context, Frame, Margin, RichText, Sense, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use kyf_app::model::{Document, ObjectId};
use kyf_app::plan::{Draft, Plan};
use kyf_app::samples::Template;
use kyf_app::session::Session;
use kyf_app::shortcuts::{Action, Arrow, Key};
use kyf_app::texts::Notice;
use kyf_app::tools::{Buttons, Effect, Input, Tools};
use kyf_app::workspace::Workspace;
use kyf_app::{samples, trial};

/// Les schémas proposés, tous inventés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// Le réseau d'un siège.
    Siege,
    /// Un modèle intégré à kyfRev.
    Template(Template),
    /// Un réseau fabriqué, avec ce nombre d'équipements.
    Generated(usize),
}

impl Sample {
    /// Dans l'ordre du menu.
    pub const ALL: [Self; 9] = [
        Self::Siege,
        Self::Template(Template::SmallOffice),
        Self::Template(Template::Floor),
        Self::Template(Template::RemoteSite),
        Self::Template(Template::Lab),
        Self::Template(Template::DataCenter),
        Self::Generated(50),
        Self::Generated(500),
        Self::Generated(2000),
    ];

    /// Le nom montré.
    pub fn name(self) -> &'static str {
        match self {
            Self::Siege => "Réseau du siège",
            Self::Template(Template::SmallOffice) => "Petit bureau",
            Self::Template(Template::Floor) => "Étage type",
            Self::Template(Template::RemoteSite) => "Site distant",
            Self::Template(Template::Lab) => "Lab TP",
            Self::Template(Template::DataCenter) => "Datacenter",
            Self::Generated(50) => "50 équipements",
            Self::Generated(500) => "500 équipements",
            Self::Generated(_) => "2 000 équipements",
        }
    }

    /// Le schéma. Vide si l'exemple est abîmé : les essais de `kyf_app` l'excluent.
    pub fn document(self) -> Document {
        match self {
            Self::Siege => samples::siege().unwrap_or_default(),
            Self::Template(template) => samples::template(template).unwrap_or_default(),
            Self::Generated(count) => samples::generated(count).unwrap_or_default(),
        }
    }
}

/// L'état de la fenêtre.
pub struct App {
    /// Les schémas ouverts. `None` désigne un document qui n'est pas dans le menu.
    open: Workspace<Option<Sample>>,
    /// Ceux du schéma qui se voit.
    drawings: Drawings,
    canvas: Canvas,
    tools: Tools,
    worker: Worker,
    search: Search,
    menu: Menu,
    notices: Notices,
    closing: Closing,
    meter: Meter,
    measures: bool,
    graphics: String,
    fitted: bool,
    /// Le champ ou le bouton qui avait le clavier à la fin de la dernière image, et vrai si c'est un champ.
    keyboard: Option<(egui::Id, bool)>,
    /// La couleur du plan à la dernière image.
    ground: Color32,
    #[cfg(windows)]
    native: crate::native::Native,
}

impl App {
    /// Règle egui et ouvre le premier schéma.
    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        theme::install(&context.egui_ctx);
        let graphics = context.wgpu_render_state.as_ref().map_or_else(
            || "inconnue".to_owned(),
            |state| {
                let info = state.adapter.get_info();
                format!("{} ({:?})", info.name, info.backend)
            },
        );
        Self::with(Sample::Siege, graphics)
    }

    /// Une application sans fenêtre, pour les essais. Il faut avoir appelé [`theme::install`].
    pub fn with(sample: Sample, graphics: String) -> Self {
        Self::start(Some(sample), sample.document(), graphics)
    }

    /// Ouvre un document qui n'est pas dans le menu, pour les mesures.
    pub fn open(document: Document, graphics: String) -> Self {
        Self::start(None, document, graphics)
    }

    fn start(sample: Option<Sample>, document: Document, graphics: String) -> Self {
        Self {
            drawings: drawings(&document),
            open: Workspace::new(sample, Session::new(document)),
            canvas: Canvas::default(),
            tools: Tools::default(),
            worker: Worker::default(),
            search: Search::default(),
            menu: Menu::default(),
            notices: Notices::default(),
            closing: Closing::default(),
            meter: Meter::default(),
            measures: false,
            graphics,
            fitted: false,
            keyboard: None,
            ground: Color32::BLACK,
            #[cfg(windows)]
            native: crate::native::Native::default(),
        }
    }

    /// Remplace le calcul du plan, pour les essais.
    pub fn compute_with(&mut self, compute: fn(Draft) -> Plan) {
        self.worker = Worker::with(compute);
    }

    /// Le schéma ouvert, pour changer sa vue.
    pub fn session_mut(&mut self) -> &mut Session {
        self.open.session_mut()
    }

    /// Le schéma ouvert, en lecture.
    pub fn session(&self) -> &Session {
        self.open.session()
    }

    /// Les outils, en lecture.
    pub fn tools(&self) -> &Tools {
        &self.tools
    }

    /// Éléments peints à la dernière image.
    pub fn painted(&self) -> usize {
        self.canvas.painted
    }

    /// Le texte cherché.
    pub fn searched(&self) -> &str {
        self.search.text()
    }

    /// Vrai si le plan à l'écran est celui du document.
    pub fn is_settled(&self) -> bool {
        !self.worker.is_busy() && self.session().draft().is_none()
    }

    /// Passe à un autre schéma. Celui que l'on quitte garde ses changements, ses annulations et sa vue.
    fn choose(&mut self, sample: Sample) {
        if *self.open.key() == Some(sample) {
            return;
        }
        self.let_go();
        // L'essai mène la vue : elle est rendue au schéma que l'on quitte.
        self.finish(false);
        self.fitted = !self.open.open(Some(sample), || sample.document());
        self.drawings = drawings(self.session().document());
        self.canvas = Canvas::default();
        self.search = Search::default();
        self.notices = Notices::default();
        self.meter = Meter::default();
    }

    /// Abandonne le geste en cours.
    fn let_go(&mut self) {
        // Un geste abandonné ne demande rien à la fenêtre.
        let _ = self.tools.handle(Input::FocusLost, self.open.session_mut());
    }

    /// À chaque image, même fenêtre réduite : une fermeture demandée passe par une question si quelque chose serait perdu.
    pub fn watch_closing(&mut self, ctx: &Context) {
        let (open, tools) = (&mut self.open, &mut self.tools);
        self.closing.watch(ctx, || {
            drop_objects(ctx, tools, open.session_mut());
            open.changed().next().is_some()
        });
    }

    /// Dessine une image. `work` : travail du processeur pour l'image précédente, en secondes.
    pub fn show(&mut self, ui: &mut Ui, work: Option<f32>) {
        let size = ui.available_size();
        let (width, height) = (f64::from(size.x), f64::from(size.y));
        let palette = Palette::now(ui.ctx());
        self.ground = theme::background(ui.ctx());
        let bars = Bars::new(ui);
        self.session_mut().resize(width, height);
        if !std::mem::replace(&mut self.fitted, true) {
            self.session_mut().fit(bars.insets());
        }
        let now = ui.input(|input| input.time);
        self.meter.frame(now, work);
        match self.meter.progress(now) {
            Some(done) if done >= 1.0 => self.finish(true),
            Some(done) => {
                let view = trial::view_at(self.session(), done, width, height);
                self.session_mut().set_view(view);
                ui.ctx().request_repaint();
            }
            None => {}
        }

        // Le plan arrivé depuis la dernière image se voit dès celle-ci.
        self.compute(ui.ctx());
        if self.closing.asks() && self.tools.is_busy() {
            self.let_go();
        }
        let around = Around {
            insets: bars.insets(),
            locked: self.meter.running(),
            held: self.closing.asks() || egui::Popup::is_any_open(ui.ctx()),
        };
        let corner = ui.max_rect().min;
        let session = self.open.session_mut();
        let effects = self
            .canvas
            .show(ui, session, &mut self.drawings, &mut self.tools, around);
        for effect in effects {
            self.obey(effect, corner, &bars, around.held, ui.ctx());
        }

        // Avant les barres : Tab y mène juste après le plan.
        let version = self.session().version();
        if self.closing.asks() {
            self.notices.wait(ui);
        } else if let (true, has_keyboard) = self.notices.show(ui, &palette, version, bars.bottom()) {
            self.act(Action::Undo, corner, &bars, ui.ctx());
            if has_keyboard && let Some(entry) = self.session().spots().current {
                self.give_keyboard(ui, &entry.id, &bars);
            }
        }
        let state = State {
            session: self.open.session(),
            sample: *self.open.key(),
            tool: self.tools.tool(),
        };
        let asks = bars.show(ui, &palette, &state, &mut self.search);
        for ask in asks {
            match ask {
                Ask::Do(action) => self.act(action, corner, &bars, ui.ctx()),
                Ask::Open(sample) => self.choose(sample),
                Ask::Dress(theme) => ui.ctx().set_theme(theme),
                Ask::Reveal(id) => {
                    self.session_mut().reveal(&id);
                    self.search.close();
                    // Suppr et les flèches agissent sur lui, pas sur ce qui avait le clavier.
                    self.give_keyboard(ui, &id, &bars);
                }
            }
            ui.ctx().request_repaint();
        }
        if self.measures {
            self.panel(ui, &palette, bars.top() - EDGE + BETWEEN);
        }
        if let Some(action) = self.menu.show(ui, &palette, self.open.session()) {
            let target = self.menu.target().to_vec();
            self.session_mut().select_only(target);
            self.act(action, corner, &bars, ui.ctx());
        }
        if self.closing.asks() {
            let changed = self.open.changed();
            let names: Vec<&str> = changed
                .map(|key| key.map_or("Autre schéma", Sample::name))
                .collect();
            if names.is_empty() {
                self.closing.forget();
                ui.ctx().request_repaint();
            } else {
                self.closing.show(ui, &palette, &names);
            }
        }
        let focused = ui.memory(|memory| memory.focused());
        let focused = focused.filter(|_| !self.canvas.has_keyboard(ui));
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        // Ce qui vient de changer se calcule sans attendre l'image suivante.
        self.compute(ui.ctx());
    }

    fn give_keyboard(&mut self, ui: &Ui, id: &ObjectId, bars: &Bars) {
        let session = self.open.session_mut();
        self.canvas.give_keyboard(ui, session, id, bars.insets());
    }

    /// Reçoit le plan calculé, et lance le suivant. Un calcul qui échoue ne ferme rien : l'ancien plan reste, et on peut annuler.
    fn compute(&mut self, ctx: &Context) {
        let session = self.open.session_mut();
        if self.worker.update(ctx, session) {
            let version = session.version();
            // Après « Annuler » ou « Rétablir », ce qui a échoué n'est pas la dernière action : l'annuler déferait autre chose.
            let is_new = session.can_undo() && !session.can_redo();
            let notice = Notice {
                name: None,
                text: "Le plan ne peut pas se redessiner avec ce changement.".to_owned(),
                undoes: is_new.then_some(version),
            };
            self.notices.say(notice, version);
            ctx.request_repaint();
        }
    }

    /// Fait une action de la table, pour un bouton ou un menu.
    fn act(&mut self, action: Action, corner: egui::Pos2, bars: &Bars, ctx: &Context) {
        let effect = self.tools.act(action, self.open.session_mut());
        self.obey(effect, corner, bars, false, ctx);
        ctx.request_repaint();
    }

    /// Fait ce que demandent les outils. `held` : un menu ou une question était ouvert, et Échap est pour lui.
    fn obey(&mut self, effect: Effect, corner: egui::Pos2, bars: &Bars, held: bool, ctx: &Context) {
        match effect {
            Effect::None | Effect::Taken => {}
            Effect::Say(notice) => {
                let version = self.session().version();
                self.notices.say(notice, version);
            }
            Effect::Menu { at } => {
                let at = corner + vec2(at.x as f32, at.y as f32);
                self.menu.open(at, self.open.session());
                ctx.request_repaint();
            }
            Effect::Window(Action::Fit) => self.session_mut().fit(bars.insets()),
            Effect::Window(Action::Measures) if self.closing.asks() => {}
            Effect::Window(Action::Measures) => self.measures = !self.measures,
            Effect::Window(Action::Cancel) if held => {}
            Effect::Window(Action::Cancel) => {
                // Un appui, un effet. Un bouton disparu depuis n'avait plus le clavier.
                let keyboard = self.keyboard.filter(|(id, _)| ctx.read_response(*id).is_some());
                if self.meter.running() {
                    self.finish(false);
                } else if let Some((_, is_field)) = keyboard {
                    // egui vient de reprendre le clavier. Quitter le champ ferme aussi ce qu'il a trouvé.
                    if is_field {
                        self.search.close();
                    }
                } else if !self.search.close() {
                    self.session_mut().select(None);
                }
            }
            // Les autres actions, les outils les font eux-mêmes.
            Effect::Window(_) => {}
            Effect::Failed(refused) => {
                let notice = Notice {
                    name: None,
                    text: format!("Rien n'a changé : cette action a échoué ({}).", refused.code()),
                    undoes: None,
                };
                let version = self.session().version();
                self.notices.say(notice, version);
            }
        }
    }

    fn finish(&mut self, keep: bool) {
        if let Some(view) = self.meter.stop(keep) {
            self.session_mut().set_view(view);
        }
    }

    fn panel(&mut self, ui: &Ui, palette: &Palette, top: f32) {
        const WIDTH: f32 = 316.0;
        let now = ui.input(|input| input.time);
        let mut start = false;
        island(
            ui,
            palette,
            "Mesures",
            Align2::RIGHT_TOP,
            vec2(-EDGE, top),
            |ui| {
                ui.set_width(WIDTH);
                Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(RichText::new("Mesures").font(strong(TEXT)));
                    let outcome = self.meter.outcome.or_else(|| self.meter.recent());
                    self.table(ui, palette, outcome);
                    let small = |text: String| RichText::new(text).font(regular(SMALL)).color(palette.second);
                    ui.label(small(self.counted()));
                    ui.label(small(format!("Carte graphique : {}", self.graphics)));
                    if let Some(done) = self.meter.progress(now) {
                        let left = ((1.0 - done) * trial::DURATION).ceil();
                        ui.label(
                            RichText::new(format!("Essai en cours, encore {left} s")).font(strong(TEXT)),
                        );
                    } else if let Some(outcome) = self.meter.outcome {
                        ui.label(RichText::new(verdict(&outcome)).font(strong(TEXT)));
                    }
                    ui.horizontal(|ui| {
                        let idle = !self.meter.running();
                        start = Button::text("Lancer l'essai", Look::Primary)
                            .enabled(idle)
                            .show(ui, palette)
                            .clicked();
                        if Button::text("Copier les mesures", Look::Framed)
                            .show(ui, palette)
                            .clicked()
                        {
                            let report = self.report(ui.ctx());
                            ui.ctx().copy_text(report);
                        }
                    });
                });
            },
        );
        if start {
            // Les flèches tenues ou un geste n'ont plus cours : l'essai mène la vue.
            self.let_go();
            self.meter.start(now, self.session().view());
            ui.ctx().request_repaint();
        }
    }

    fn table(&self, ui: &mut Ui, palette: &Palette, outcome: Option<Outcome>) {
        let columns = [0.0, 150.0, 230.0];
        let mut line = |cells: [String; 3], header: bool| {
            let (rect, response) = ui.allocate_exact_size(vec2(300.0, 20.0), Sense::hover());
            let spoken = cells.join(" ");
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
            for (cell, x) in cells.iter().zip(columns) {
                let color = if header { palette.second } else { palette.ink };
                let font = regular(if header { SMALL } else { TEXT });
                let place = pos2(rect.left() + x, rect.center().y);
                ui.painter().text(place, Align2::LEFT_CENTER, cell, font, color);
            }
        };
        line(["En ms", "Entre images", "Travail"].map(str::to_owned), true);
        for (name, read) in ROWS {
            let cell = |summary: Option<trial::Summary>| {
                summary
                    .filter(|summary| summary.count > 0)
                    .map_or_else(|| "–".to_owned(), |summary| decimal(read(&summary)))
            };
            line(
                [
                    name.to_owned(),
                    cell(outcome.map(|outcome| outcome.gaps)),
                    cell(outcome.map(|outcome| outcome.work)),
                ],
                false,
            );
        }
    }

    fn counted(&self) -> String {
        format!(
            "Éléments dessinés : {} sur {}",
            self.canvas.painted,
            self.session().scene().items.len()
        )
    }

    /// Les mesures en texte, à coller dans un message.
    fn report(&self, ctx: &egui::Context) -> String {
        let size = ctx.content_rect().size() * ctx.pixels_per_point();
        let mut lines = vec![
            format!(
                "kyfTopo {}, {}",
                env!("CARGO_PKG_VERSION"),
                self.session().document().title()
            ),
            format!(
                "Fenêtre : {:.0} x {:.0} pixels, échelle {:.0} %",
                size.x,
                size.y,
                ctx.pixels_per_point() * 100.0
            ),
            format!("Carte graphique : {}", self.graphics),
            self.counted(),
        ];
        let series = self.meter.outcome.or_else(|| self.meter.recent());
        if let Some(outcome) = series {
            for (name, read) in ROWS {
                lines.push(format!(
                    "{name} : {} ms entre images, {} ms de travail",
                    decimal(read(&outcome.gaps)),
                    decimal(read(&outcome.work))
                ));
            }
            lines.push(format!("Images relevées : {}", outcome.gaps.count));
        }
        lines.push(self.meter.outcome.map_or_else(
            || "Essai pas encore lancé".to_owned(),
            |outcome| verdict(&outcome),
        ));
        lines.join("\n")
    }
}

/// Termine un déplacement en cours comme si tout se relâchait : il compte alors parmi les changements. Un échec remet tout en
/// place, et il n'y a rien à perdre.
fn drop_objects(ctx: &Context, tools: &mut Tools, session: &mut Session) {
    if session.dragged().is_none() {
        return;
    }
    let tick = Input::Tick {
        seconds: 0.0,
        mods: input::mods(ctx.input(|input| input.modifiers)),
        buttons: Buttons::default(),
    };
    let _ = tools.handle(tick, session);
    for arrow in Arrow::ALL {
        let _ = tools.handle(Input::KeyUp(Key::Arrow(arrow)), session);
    }
}

fn drawings(document: &Document) -> Drawings {
    Drawings::new(document.devices().iter().map(|device| &device.kind))
}

type Read = fn(&trial::Summary) -> f64;
const ROWS: [(&str, Read); 4] = [
    ("Médiane", |summary| summary.median),
    ("95 %", |summary| summary.p95),
    ("99 %", |summary| summary.p99),
    ("Pire", |summary| summary.worst),
];

/// Le résultat de l'essai, en clair.
fn verdict(outcome: &Outcome) -> String {
    let mut late = Vec::new();
    for (share, value, limit) in [
        ("95 %", outcome.gaps.p95, trial::LIMIT_95),
        ("99 %", outcome.gaps.p99, trial::LIMIT_99),
    ] {
        if value > limit + crate::meter::TOLERANCE {
            late.push(format!(
                "{share} des images en {} ms, au lieu de {}",
                decimal(value),
                decimal(limit)
            ));
        }
    }
    if late.is_empty() {
        "Essai tenu : le plan suit à 60 images par seconde".to_owned()
    } else {
        format!("Essai non tenu : {}", late.join(" ; "))
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        self.ground.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.watch_closing(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.native.update(ui.ctx(), frame);
        self.show(ui, frame.info().cpu_usage);
    }
}
