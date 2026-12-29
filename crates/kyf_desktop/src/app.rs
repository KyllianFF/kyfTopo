//! L'application : le plan, trois îlots et le panneau « Mesures ». Provisoire, le temps du lot 1.

use crate::canvas::Canvas;
use crate::drawings::Drawings;
use crate::meter::{Meter, Outcome, decimal};
use crate::theme::{self, Palette, RADIUS_TOUCH, SMALL, TEXT, regular, strong};
use crate::widgets::{Button, Glyph, HEIGHT, Look, focus_ring, island, panel_frame, row};
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Key, Margin, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind,
    Theme, Ui, WidgetInfo,
    accesskit::{Live, Role},
    pos2, vec2,
};
use kyf_app::model::{Document, ObjectId};
use kyf_app::samples::Template;
use kyf_app::session::{Insets, Session};
use kyf_app::{samples, trial};

/// Écart entre un îlot et le bord de la fenêtre.
const EDGE: f32 = 12.0;
/// Hauteur d'un îlot.
const ISLAND: f32 = HEIGHT + 10.0;
/// Résultats de recherche montrés.
const RESULTS: usize = 8;
/// Quand la recherche ne trouve rien.
const NOBODY: &str = "Aucun équipement trouvé";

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

#[derive(Default)]
struct Search {
    text: String,
    chosen: usize,
}

/// L'état de la fenêtre.
pub struct App {
    sample: Option<Sample>,
    session: Session,
    drawings: Drawings,
    canvas: Canvas,
    search: Search,
    meter: Meter,
    measures: bool,
    graphics: String,
    fitted: bool,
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
        Self {
            sample: Some(sample),
            ..Self::open(sample.document(), graphics)
        }
    }

    /// Ouvre un document qui n'est pas dans le menu, pour les mesures.
    pub fn open(document: Document, graphics: String) -> Self {
        let drawings = Drawings::new(document.devices().iter().map(|device| &device.kind));
        Self {
            sample: None,
            session: Session::new(document),
            drawings,
            canvas: Canvas::default(),
            search: Search::default(),
            meter: Meter::default(),
            measures: false,
            graphics,
            fitted: false,
            #[cfg(windows)]
            native: crate::native::Native::default(),
        }
    }

    /// Le schéma ouvert, pour changer sa vue.
    pub fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Le schéma ouvert, en lecture.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Éléments peints à la dernière image.
    pub fn painted(&self) -> usize {
        self.canvas.painted
    }

    /// Le texte cherché.
    pub fn searched(&self) -> &str {
        &self.search.text
    }

    fn choose(&mut self, sample: Sample) {
        let next = Self::with(sample, std::mem::take(&mut self.graphics));
        *self = Self {
            measures: self.measures,
            ..next
        };
    }

    /// Dessine une image. `work` : travail du processeur pour l'image précédente, en secondes.
    pub fn show(&mut self, ui: &mut Ui, work: Option<f32>) {
        let size = ui.available_size();
        let (width, height) = (f64::from(size.x), f64::from(size.y));
        self.session.resize(width, height);
        if !std::mem::replace(&mut self.fitted, true) {
            self.fit();
        }
        let now = ui.input(|input| input.time);
        self.meter.frame(now, work);
        self.keyboard(ui);
        match self.meter.progress(now) {
            Some(done) if done >= 1.0 => self.finish(true),
            Some(done) => {
                let view = trial::view_at(&self.session, done, width, height);
                self.session.set_view(view);
                ui.ctx().request_repaint();
            }
            None => {}
        }

        let palette = Palette::of(ui.ctx().theme());
        let locked = self.meter.running();
        self.canvas
            .show(ui, &mut self.session, &mut self.drawings, locked);
        self.samples(ui, &palette);
        self.tools(ui, &palette);
        self.zoom(ui, &palette);
        if self.measures {
            self.panel(ui, &palette);
        }
    }

    fn fit(&mut self) {
        self.session.fit(Insets {
            side: f64::from(EDGE) * 2.0,
            top: f64::from(ISLAND + EDGE * 2.0),
            bottom: f64::from(ISLAND + EDGE * 2.0),
        });
    }

    fn finish(&mut self, keep: bool) {
        if let Some(view) = self.meter.stop(keep) {
            self.session.set_view(view);
        }
    }

    fn keyboard(&mut self, ui: &Ui) {
        let menu = egui::Popup::is_any_open(ui.ctx());
        let pressed = |modifiers: Modifiers, key: Key| {
            // Sur un clavier AZERTY, Ctrl et la touche « 0 » ne donnent pas un 0 : la place de la touche compte aussi.
            ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(event, egui::Event::Key { key: logical, physical_key, pressed: true, modifiers: held, .. }
                        if (*logical == key || *physical_key == Some(key)) && held.matches_logically(modifiers))
                })
            })
        };
        if pressed(Modifiers::NONE, Key::F12) {
            self.measures = !self.measures;
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) && !menu {
            if self.meter.running() {
                self.finish(false);
            } else if self.search.text.is_empty() {
                self.session.select(None);
            } else {
                self.search = Search::default();
            }
        }
        if self.meter.running() {
            return;
        }
        if pressed(Modifiers::COMMAND, Key::Num0) {
            self.session.zoom_reset();
        }
        if pressed(Modifiers::COMMAND, Key::Num1) {
            self.fit();
        }
        // Dans un champ, un signe s'écrit. Un bouton qui a le focus n'en fait rien : il reste au plan.
        let typing = ui.ctx().text_edit_focused();
        // Le signe lui-même, où qu'il soit sur le clavier. La répétition de la touche compte.
        for event in ui.input(|input| input.events.clone()) {
            match event {
                egui::Event::Text(text) if !typing => match text.as_str() {
                    "+" => self.session.zoom_step(true),
                    "-" => self.session.zoom_step(false),
                    _ => {}
                },
                // Avec Ctrl, Windows n'envoie pas de texte. « = » porte le signe + sur la plupart des claviers.
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command => match key {
                    Key::Plus | Key::Equals => self.session.zoom_step(true),
                    Key::Minus => self.session.zoom_step(false),
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn samples(&mut self, ui: &Ui, palette: &Palette) {
        let shown = self.sample.map_or("Autre schéma", Sample::name);
        let mut picked = None;
        island(ui, palette, "Schéma", Align2::LEFT_TOP, vec2(EDGE, EDGE), |ui| {
            let name = format!("Schéma ouvert : {shown}");
            let button = Button::text(&name, Look::Bare)
                .shows(shown)
                .opens_list()
                .width(172.0)
                .show(ui, palette);
            egui::Popup::menu(&button)
                .anchor(button.rect.expand(5.0))
                .accessible_name("Choisir un schéma")
                .gap(3.0)
                .frame(panel_frame(palette).stroke(Stroke::new(1.0, palette.border)))
                .show(|ui| {
                    for sample in Sample::ALL {
                        let on = self.sample == Some(sample);
                        if row(ui, palette, Role::MenuItemRadio, sample.name(), on, 172.0).clicked() {
                            picked = Some(sample);
                        }
                    }
                });
        });
        if let Some(sample) = picked {
            self.choose(sample);
        }
    }

    fn tools(&mut self, ui: &Ui, palette: &Palette) {
        // À gauche, l'îlot du schéma ; à droite, le champ prend ce qui reste.
        let field = (ui.max_rect().width() - 180.0 - HEIGHT - 4.0 * EDGE - 16.0).clamp(140.0, 260.0);
        island(
            ui,
            palette,
            "Outils",
            Align2::RIGHT_TOP,
            vec2(-EDGE, EDGE),
            |ui| {
                ui.horizontal(|ui| {
                    self.search(ui, palette, field);
                    let (name, glyph, next) = if palette.dark {
                        ("Passer au thème clair", Glyph::Sun, Theme::Light)
                    } else {
                        ("Passer au thème foncé", Glyph::Moon, Theme::Dark)
                    };
                    if Button::glyph(name, glyph).show(ui, palette).clicked() {
                        ui.ctx().set_theme(next);
                    }
                });
            },
        );
    }

    fn search(&mut self, ui: &mut Ui, palette: &Palette, width: f32) {
        const NAME: &str = "Chercher un équipement";
        let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
        // Un enfant à part : ce qu’on y pose ne décale pas le bouton suivant.
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let id = ui.scope_id().with("search");
        let open = !self.search.text.trim().is_empty();
        let mut accepted = false;
        if open && ui.memory(|memory| memory.has_focus(id)) {
            // Prises avant le champ, qui s'en servirait pour bouger le curseur.
            let (down, up, enter) = ui.input_mut(|input| {
                (
                    input.consume_key(Modifiers::NONE, Key::ArrowDown),
                    input.consume_key(Modifiers::NONE, Key::ArrowUp),
                    input.consume_key(Modifiers::NONE, Key::Enter),
                )
            });
            if down {
                self.search.chosen += 1;
            }
            if up {
                self.search.chosen = self.search.chosen.saturating_sub(1);
            }
            accepted = enter;
        }

        let corner = CornerRadius::same(RADIUS_TOUCH);
        ui.painter().rect(
            rect,
            corner,
            palette.field,
            Stroke::new(1.0, palette.border),
            StrokeKind::Inside,
        );
        Glyph::Search.paint(
            ui.painter(),
            pos2(rect.left() + 18.0, rect.center().y),
            palette.second,
        );
        let inside = Rect::from_min_max(
            rect.min + vec2(32.0, 0.0),
            rect.max - vec2(if open { HEIGHT } else { 8.0 }, 0.0),
        );
        let field = egui::TextEdit::singleline(&mut self.search.text)
            .id(id)
            .hint_text(RichText::new(NAME).color(palette.second))
            .font(regular(TEXT))
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .min_size(inside.size())
            .desired_width(inside.width());
        let response = ui.put(inside, field);
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_label(NAME.to_owned());
            node.set_description("Par son nom ou son adresse".to_owned());
        });
        focus_ring(ui, &response, rect, palette);
        if response.changed() {
            self.search.chosen = 0;
        }
        let found = self.session.search(&self.search.text, usize::MAX);
        let total = found.len();
        let found: Vec<(ObjectId, String)> = found
            .into_iter()
            .take(RESULTS)
            .map(|found| {
                let name = &found.device.name;
                // Trouvé par son adresse : elle dit pourquoi il est là.
                let text = found
                    .address
                    .map_or_else(|| name.clone(), |address| format!("{name} · {address}"));
                (found.device.id.clone(), text)
            })
            .collect();
        let text = if open { said(&found, total) } else { String::new() };
        announce(ui, rect.min, &text);
        if !open {
            return;
        }

        let clear = Rect::from_min_size(pos2(rect.right() - HEIGHT, rect.top()), vec2(HEIGHT, HEIGHT));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(clear));
        if Button::glyph("Effacer la recherche", Glyph::Close)
            .show(&mut child, palette)
            .clicked()
        {
            self.search = Search::default();
            return;
        }

        self.search.chosen = self.search.chosen.min(found.len().saturating_sub(1));
        let mut wanted = found
            .get(self.search.chosen)
            .filter(|_| accepted)
            .map(|(id, _)| id.clone());
        egui::Area::new(ui.scope_id().with("results"))
            .accessible_name("Équipements trouvés")
            .role(Role::ListBox)
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(rect.left(), rect.bottom() + 9.0))
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                panel_frame(palette)
                    .stroke(Stroke::new(1.0, palette.border))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if found.is_empty() {
                            ui.add_sized(
                                vec2(width - 10.0, 30.0),
                                egui::Label::new(RichText::new(NOBODY).color(palette.second)),
                            );
                        }
                        for (rank, (device, name)) in found.iter().enumerate() {
                            let on = rank == self.search.chosen;
                            let row = row(ui, palette, Role::ListBoxOption, name, on, width - 10.0);
                            if on {
                                // Le focus reste dans le champ : c'est lui qui désigne la ligne retenue.
                                ui.ctx().accesskit_node_builder(id, |node| {
                                    node.set_active_descendant(row.id.accesskit_id());
                                });
                            }
                            if row.clicked() {
                                wanted = Some(device.clone());
                            }
                        }
                    });
            });
        if let Some(id) = wanted {
            self.session.reveal(&id);
            self.search = Search::default();
        }
    }

    fn zoom(&mut self, ui: &Ui, palette: &Palette) {
        let percent = format!("{:.0} %", self.session.view().zoom * 100.0);
        island(
            ui,
            palette,
            "Zoom",
            Align2::CENTER_BOTTOM,
            vec2(0.0, -EDGE),
            |ui| {
                ui.horizontal(|ui| {
                    if Button::glyph("Zoom arrière", Glyph::Minus)
                        .show(ui, palette)
                        .clicked()
                    {
                        self.session.zoom_step(false);
                    }
                    let name = format!("Zoom : {percent}. Revenir à 100 %");
                    if Button::text(&name, Look::Bare)
                        .shows(&percent)
                        .width(62.0)
                        .show(ui, palette)
                        .on_hover_text("Revenir à 100 % (Ctrl+0)")
                        .clicked()
                    {
                        self.session.zoom_reset();
                    }
                    if Button::glyph("Zoom avant", Glyph::Plus)
                        .show(ui, palette)
                        .clicked()
                    {
                        self.session.zoom_step(true);
                    }
                    if Button::glyph("Tout voir (Ctrl+1)", Glyph::Fit)
                        .show(ui, palette)
                        .clicked()
                    {
                        self.fit();
                    }
                });
            },
        );
    }

    fn panel(&mut self, ui: &Ui, palette: &Palette) {
        const WIDTH: f32 = 316.0;
        let now = ui.input(|input| input.time);
        let mut start = false;
        island(
            ui,
            palette,
            "Mesures",
            Align2::RIGHT_TOP,
            vec2(-EDGE, EDGE * 2.0 + ISLAND),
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
            self.meter.start(now, self.session.view());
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
            self.session.scene().items.len()
        )
    }

    /// Les mesures en texte, à coller dans un message.
    fn report(&self, ctx: &egui::Context) -> String {
        let size = ctx.content_rect().size() * ctx.pixels_per_point();
        let mut lines = vec![
            format!(
                "kyfTopo {}, {}",
                env!("CARGO_PKG_VERSION"),
                self.session.document().title()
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

/// Ce que la recherche a trouvé, en une phrase : le nombre, puis la première ligne.
fn said(found: &[(ObjectId, String)], total: usize) -> String {
    match found {
        [] => NOBODY.to_owned(),
        [(_, name)] => format!("1 équipement, {name}"),
        [(_, name), ..] if total > found.len() => {
            format!("{} équipements sur {total}, {name}", found.len())
        }
        [(_, name), ..] => format!("{total} équipements, {name}"),
    }
}

/// Fait dire un texte par le lecteur d'écran, sans couper ce qu'il dit. Le nœud existe toujours : seul son
/// changement est annoncé.
fn announce(ui: &Ui, corner: egui::Pos2, text: &str) {
    let rect = Rect::from_min_size(corner, vec2(1.0, 1.0));
    let node = ui.interact(rect, ui.scope_id().with("announce"), Sense::hover());
    node.widget_info(|| WidgetInfo::labeled(Role::Status, true, text));
    ui.ctx().accesskit_node_builder(node.id, |node| {
        node.set_live(Live::Polite);
    });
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
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let theme = if visuals.dark_mode {
            Theme::Dark
        } else {
            Theme::Light
        };
        theme::background(theme).to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.native.update(ui.ctx(), frame);
        self.show(ui, frame.info().cpu_usage);
    }
}
