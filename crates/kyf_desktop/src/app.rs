//! L'application : les schémas ouverts, le plan, ses barres, et le panneau « Mesures ».

mod addressing;
mod areas;
mod cable;
mod files;
mod home;
mod neighbours;
mod notes;
mod pages;
mod past;
mod preferences;
mod presenting;
mod refused_texts;
mod relations;
mod review;
mod tidying;
mod typing;
mod vlans;

use crate::addressing::Panel as Addressing;
use crate::asking::Asking;
use crate::band;
use crate::bar::{self, Ask, BETWEEN, Bars, EDGE, State};
use crate::cables::{CableBar, Change};
use crate::calls::Calls;
use crate::canvas::{Around, Canvas};
use crate::catalog::{Catalog, Pick};
use crate::dialogs::{Dialogs, Without};
use crate::display;
use crate::drawer::Drawer;
use crate::drawings::Drawings;
use crate::echo;
use crate::home::{Home, Key as RowKey};
use crate::input;
use crate::insert::{Insert, Wanted};
use crate::legend::Panel as Legend;
use crate::menu::{Choice, Menu};
use crate::meter::{Meter, Outcome, decimal};
use crate::neighbours::Counts;
use crate::notice::{Notices, Pressed};
use crate::open::Open;
use crate::pages::Pages;
use crate::plug;
use crate::ports::{self, Ports};
use crate::preferences::{self as page, Preferences};
use crate::properties::Properties;
use crate::properties::all::AllRelations;
use crate::properties::vlans::Vlans;
use crate::relations::small::RelationBar;
use crate::rename::{Named, Rename, Small, Then};
use crate::review::{Review, Travel};
use crate::search::Search;
use crate::settings::Settings;
use crate::start::{self, Start};
use crate::store::{Nowhere, Store};
use crate::theme::{self, Palette, SMALL, TEXT, regular, strong};
use crate::tidying::{Compute, Tidying};
use crate::versions::Versions;
use crate::views;
use crate::widgets::{Button, Keyed, Look, island};
use crate::worker::Worker;
use crate::writing::Writing;
use eframe::egui::{
    self, Align, Align2, Color32, Context, Frame, Id, LayerId, Margin, Order, Rect, RichText, Sense, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use files::Files;
use kyf_app::catalog::{self, DeviceKind};
use kyf_app::clipboard::Clipboard;
use kyf_app::files::{Disks, Folders, Work};
use kyf_app::model::{Document, Medium, ObjectId};
use kyf_app::plan::{Draft, Plan, Version};
use kyf_app::samples::Template;
use kyf_app::session::{Insets, Refused, Session};
use kyf_app::shortcuts::{Action, Arrow, Key};
use kyf_app::texts::{self, Notice};
use kyf_app::tools::{Buttons, Effect, Input, Tools};
use kyf_app::{AreaSetting, Command};
use kyf_app::{Arrange, Side, arrange, samples, trial};
use kyf_app::{area_texts, note_texts};
use kyf_scene::Point;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Ce qui se lit sur un schéma vide : la largeur du texte, sa taille, et sa place sous les barres.
const START: (f32, f32, f32) = (456.0, 14.5, 32.0);
const START_TEXT: &str = "Commencez par « Ajouter », en bas : choisissez un équipement, puis cliquez sur le plan. Ou tapez  `/`  sur le plan.";
/// Un message quand « Adressage » couvre le plan : au-dessus de sa réserve.
const LOW: f32 = 52.0;
/// Hauteur d'un message d'une ligne : ce qui se pose tout seul ne va pas dessous.
const NOTICE: f32 = 40.0;
/// Côté des dessins dans le catalogue, puis dans la ligne « / ».
const TILES: (f64, f64) = (44.0, 28.0);

/// Le nom du schéma vide.
const EMPTY: &str = "Nouveau schéma";

/// Les schémas proposés, tous inventés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    /// Rien encore : pour partir de zéro.
    Empty,
    /// Le réseau d'un siège.
    Siege,
    /// Un modèle intégré à kyfRev.
    Template(Template),
    /// Un réseau fabriqué, avec ce nombre d'équipements.
    Generated(usize),
}

impl Sample {
    /// Les modèles, du plus simple au plus grand.
    pub const MODELS: [Self; 6] = [
        Self::Template(Template::SmallOffice),
        Self::Template(Template::Floor),
        Self::Template(Template::RemoteSite),
        Self::Template(Template::Lab),
        Self::Template(Template::DataCenter),
        Self::Siege,
    ];
    /// Les réseaux fabriqués du panneau « Mesures ».
    pub const GENERATED: [Self; 3] = [Self::Generated(50), Self::Generated(500), Self::Generated(2000)];

    /// Le nom montré.
    pub fn name(self) -> &'static str {
        match self {
            Self::Empty => EMPTY,
            Self::Siege => "Siège",
            Self::Template(Template::SmallOffice) => "Petit bureau",
            Self::Template(Template::Floor) => "Étage",
            Self::Template(Template::RemoteSite) => "Site distant",
            Self::Template(Template::Lab) => "Lab de TP",
            Self::Template(Template::DataCenter) => "Salle serveurs",
            Self::Generated(50) => "50 équipements",
            Self::Generated(500) => "500 équipements",
            Self::Generated(_) => "2 000 équipements",
        }
    }

    /// Ce qu'il contient, en quelques mots. Vide pour ce qui n'est pas un modèle.
    pub fn detail(self) -> &'static str {
        match self {
            Self::Siege => "Pare-feu, cœur, 2 étages",
            Self::Template(Template::SmallOffice) => "Box, switch, Wi-Fi",
            Self::Template(Template::Floor) => "Switch, bornes, prises",
            Self::Template(Template::RemoteSite) => "Routeur VPN, NAS",
            Self::Template(Template::Lab) => "2 routeurs, 2 switchs",
            Self::Template(Template::DataCenter) => "Cœur, pare-feu en double",
            Self::Empty | Self::Generated(_) => "",
        }
    }

    /// Le schéma. Vide si l'exemple est abîmé : les essais de `kyf_app` l'excluent.
    pub fn document(self) -> Document {
        match self {
            Self::Empty => Document::new(EMPTY, Vec::new(), Vec::new()).unwrap_or_default(),
            Self::Siege => samples::siege().unwrap_or_default(),
            Self::Template(template) => samples::template(template).unwrap_or_default(),
            Self::Generated(count) => samples::generated(count).unwrap_or_default(),
        }
    }
}

/// L'état de la fenêtre.
pub struct App {
    /// Les schémas ouverts.
    open: Open,
    files: Files,
    /// Ce que les autres lancements demandent à cette fenêtre.
    calls: Calls,
    asking: Asking,
    /// Ceux du schéma qui se voit, et l'état du document dont ils viennent.
    drawings: Drawings,
    drawn: Option<Version>,
    /// Ceux du catalogue : tous les types, préparés la première fois qu'il s'ouvre.
    tiles: Option<Drawings>,
    canvas: Canvas,
    tools: Tools,
    worker: Worker,
    /// Le même, pour les schémas fermés que l'accueil montre.
    behind: Worker,
    search: Search,
    /// Ce qui attend l'image suivante, voir [`App::pace`].
    late: Vec<egui::Event>,
    /// Combien [`App::pace`] en a laissé passer que l'application n'a pas encore vus.
    given: usize,
    catalog: Catalog,
    insert: Insert,
    rename: Rename,
    writing: Writing,
    cable_bar: CableBar,
    relation_bar: RelationBar,
    ports: Ports,
    drawer: Drawer,
    addressing: Addressing,
    legend: Legend,
    properties: Properties,
    review: Review,
    near: Counts,
    vlans: Vlans,
    all_relations: AllRelations,
    /// Les pages dont on a déjà dit que toutes leurs relations ne se montrent pas.
    told_many: Vec<(Work, u32)>,
    /// La vue qui va à ce qu'un point met en cause.
    travel: Option<Travel>,
    /// Ce que la revue a choisi pour le montrer : ni petite barre ni « + », tant qu'on ne l'a pas choisi sur le plan.
    pointed: Vec<ObjectId>,
    /// La revue vient de se fermer au clavier : il revient au bouton qui l'ouvre.
    leaves_review: bool,
    /// La dernière saisie que le tiroir n'a pas pu garder. Le message la cite et la copie.
    lost: String,
    /// Les textes de notes que le schéma a refusés.
    refused_texts: refused_texts::RefusedTexts,
    /// Le clic en cours a quitté une saisie qui n'a rien écrit.
    gives_up: bool,
    /// Une tuile glisse depuis le catalogue.
    carries: bool,
    menu: Menu,
    tidying: Tidying,
    /// La liste des pages.
    pages: Pages,
    /// La page de la dernière image, et le schéma dont elle est.
    page: (Option<Work>, u32),
    /// La page où l'on vient d'arriver, pour le lecteur d'écran.
    arrived: String,
    start: Start,
    home: Home,
    versions: Versions,
    /// La ligne que l'on vient de retirer de l'accueil, tant qu'« Annuler » peut la rendre.
    gone: Vec<(RowKey, String)>,
    notices: Notices,
    meter: Meter,
    measures: bool,
    settings: Settings,
    /// La page « Paramètres », et où le clavier revient ensuite.
    preferences: Preferences,
    returns: Option<preferences::Return>,
    /// kyfTopo a dit qu'un réglage ne s'écrit pas.
    is_unsaved: bool,
    graphics: String,
    /// « Présenter » : le plan seul, à la place de tout le reste.
    presented: Option<Box<presenting::Shown>>,
    fitted: bool,
    /// On vient d'aller à une page que l'on n'avait jamais vue.
    uncovers: bool,
    /// Le champ ou le bouton qui avait le clavier à la fin de la dernière image, et vrai si c'est un champ.
    keyboard: Option<(egui::Id, bool)>,
    /// La couleur du plan à la dernière image.
    ground: Color32,
    #[cfg(windows)]
    native: crate::native::Native,
}

impl App {
    /// Le vrai lancement : règle egui, prend le disque et les fenêtres de Windows, et ouvre ces fichiers.
    pub fn new(context: &eframe::CreationContext<'_>, paths: Vec<PathBuf>, calls: Calls) -> Self {
        theme::install(&context.egui_ctx);
        let graphics = context.wgpu_render_state.as_ref().map_or_else(
            || "inconnue".to_owned(),
            |state| {
                let info = state.adapter.get_info();
                format!("{} ({:?})", info.name, info.backend)
            },
        );
        let ctx = context.egui_ctx.clone();
        let disks =
            Folders::local().and_then(|folders| Disks::start(folders, move || ctx.request_repaint()).ok());
        let store: Box<dyn Store> = match disks {
            Some(disks) => Box::new(disks),
            None => Box::new(Nowhere::new(false)),
        };
        #[cfg(windows)]
        let dialogs: Box<dyn Dialogs> = Box::new(crate::dialogs::System::default());
        #[cfg(not(windows))]
        let dialogs: Box<dyn Dialogs> = Box::new(Without);
        let mut app = Self::start(graphics).with_outside(store, dialogs);
        #[cfg(windows)]
        {
            let is_ours = app.native.listen(context);
            app.draw_window(is_ours);
        }
        app.set_exports(kyf_app::exporting::writer(Folders::local()));
        if let Some(folders) = Folders::local() {
            app.set_settings(&folders, &context.egui_ctx);
        }
        app.open.start = Some(Instant::now());
        app.launch(paths);
        // Derrière tout le reste : une fenêtre qui écoute est prête à ouvrir ce qu'on lui confie.
        app.set_calls(calls, &context.egui_ctx);
        app
    }

    /// Ouvre les fichiers donnés au lancement, et cherche ce qu'un autre a laissé. Sans fichier, l'accueil attend : un schéma sans fichier
    /// resté ouvert prend sa place dès qu'il arrive.
    pub fn launch(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            self.arrive_home(false);
        }
        self.open.tabs.seek_leftovers();
        self.open_paths(paths);
    }

    /// Une application sans fenêtre, pour les essais. Il faut avoir appelé [`theme::install`].
    pub fn with(sample: Sample, graphics: String) -> Self {
        if sample == Sample::Empty {
            let mut app = Self::start(graphics);
            app.open.tabs.add(Duration::ZERO);
            return app;
        }
        Self::open(sample.document(), graphics)
    }

    /// La même, sans aucun onglet, comme au lancement.
    pub fn bare(graphics: String) -> Self {
        Self::start(graphics)
    }

    /// Ouvre un document qui n'est pas dans le menu, pour les mesures.
    pub fn open(document: Document, graphics: String) -> Self {
        let mut app = Self::start(graphics);
        app.open.tabs.add_from(document, Duration::ZERO);
        app
    }

    fn start(graphics: String) -> Self {
        Self {
            drawings: drawings(&Document::default()),
            drawn: None,
            tiles: None,
            open: Open::new(Box::new(Nowhere::new(true))),
            files: Files::new(Box::new(Without)),
            calls: Calls::default(),
            asking: Asking::default(),
            canvas: Canvas::default(),
            tools: Tools::default(),
            worker: Worker::default(),
            behind: Worker::default(),
            search: Search::default(),
            late: Vec::new(),
            given: 0,
            catalog: Catalog::default(),
            insert: Insert::default(),
            rename: Rename::default(),
            writing: Writing::default(),
            cable_bar: CableBar::default(),
            relation_bar: RelationBar::default(),
            ports: Ports::default(),
            drawer: Drawer::default(),
            addressing: Addressing::default(),
            legend: Legend::default(),
            properties: Properties::default(),
            review: Review::default(),
            near: Counts::default(),
            vlans: Vlans::default(),
            all_relations: AllRelations::default(),
            told_many: Vec::new(),
            travel: None,
            pointed: Vec::new(),
            leaves_review: false,
            lost: String::new(),
            refused_texts: refused_texts::RefusedTexts::default(),
            gives_up: false,
            carries: false,
            menu: Menu::default(),
            tidying: Tidying::default(),
            pages: Pages::default(),
            page: (None, 0),
            arrived: String::new(),
            start: Start::default(),
            home: Home::default(),
            versions: Versions::default(),
            gone: Vec::new(),
            notices: Notices::default(),
            meter: Meter::default(),
            measures: false,
            settings: Settings::default(),
            preferences: Preferences::default(),
            returns: None,
            is_unsaved: false,
            graphics,
            presented: None,
            fitted: false,
            uncovers: false,
            keyboard: None,
            ground: Color32::BLACK,
            #[cfg(windows)]
            native: crate::native::Native::default(),
        }
    }

    /// Remplace le calcul du plan, pour les essais.
    pub fn compute_with(&mut self, compute: fn(Draft) -> Plan) {
        self.worker = Worker::with(compute);
        self.behind = Worker::with(compute);
    }

    /// Remplace le calcul d'un rangement, pour les essais.
    pub fn tidy_with(&mut self, compute: Compute) {
        self.tidying = Tidying::with(compute);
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

    /// Ferme le tiroir des propriétés comme sa croix : un clic ne l'ouvre plus. Pour les essais et les mesures.
    pub fn refuse_properties(&mut self) {
        self.properties.close();
    }

    /// La place du tiroir des propriétés.
    pub fn drawer_mut(&mut self) -> &mut Drawer {
        &mut self.drawer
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
        let is_ready = self.presenting().is_none_or(|own| own.is_settled());
        let is_idle = !self.worker.is_busy() && !self.tidying.is_busy();
        is_idle && self.session().draft().is_none() && is_ready
    }

    /// Un bouton de la souris finit l'image où il s'enfonce, et a la sienne quand il se relâche ; la suite attend. egui ne regarde
    /// que la dernière place du pointeur : une image lente, qui reçoit aussi les mouvements et les lettres d'après, ne verrait ni
    /// la tuile que l'on tire ni le champ où l'on vient de cliquer.
    ///
    /// Fenêtre réduite, eframe n'appelle pas [`App::show`] : il redonne ce qui est passé ici, suivi du reste. Cela revient en tête.
    ///
    /// Un double clic arrivé d'un coup n'en est plus un si les images durent 160 ms ou plus : egui le veut en 0,3 s.
    pub fn pace(&mut self, events: &mut Vec<egui::Event>) {
        let new = events.split_off(self.given.min(events.len()));
        self.late.splice(..0, events.drain(..));
        self.late.extend(new);
        let mut buttons = self
            .late
            .iter()
            .enumerate()
            .filter_map(|(rank, event)| match event {
                egui::Event::PointerButton { pressed, .. } => Some((rank, *pressed)),
                _ => None,
            });
        let end = match buttons.next() {
            Some((rank, false)) if rank > 0 => rank,
            Some((rank, _)) => rank + 1,
            None => self.late.len(),
        };
        events.extend(self.late.drain(..end));
        self.given = events.len();
    }

    /// Abandonne le geste en cours.
    fn let_go(&mut self) {
        // Un geste abandonné ne demande rien à la fenêtre.
        let (session, clipboard) = self.open.desk();
        let _ = self.tools.handle(Input::FocusLost, session, clipboard);
    }

    /// Ferme ce qui sert à ajouter et à renommer.
    fn put_away(&mut self) {
        self.catalog.close();
        self.insert.close();
        self.rename.close();
    }

    /// Le schéma se regarde seulement, peut-être depuis cette image : range ce qui servait à le modifier. Un nom ou une saisie en cours
    /// reste à son champ, qui dira pourquoi il ne se garde pas.
    fn lock_up(&mut self) {
        if self.session().changes() {
            return;
        }
        self.catalog.close();
        self.insert.close();
        self.tools.disarm(self.open.session_mut());
    }

    /// Dessine une image. `work` : travail du processeur pour l'image précédente, en secondes.
    pub fn show(&mut self, ui: &mut Ui, work: Option<f32>) {
        self.given = 0;
        if !self.late.is_empty() {
            ui.ctx().request_repaint();
        }
        let size = ui.available_size();
        let (width, height) = (f64::from(size.x), f64::from(size.y));
        let palette = Palette::now(ui.ctx());
        self.ground = theme::background(ui.ctx());
        if !self.rename.is_open() && !self.canvas.has_keyboard(ui) {
            input::spend_space(ui.ctx());
        }
        self.files.title_bar.listen(ui.ctx());
        if self.presents(ui.ctx()) {
            self.show_presenting(ui, &palette);
            return;
        }
        self.file_keys(ui);
        if !self.asks() {
            let asks = self.files.title_bar.strip.listen(ui.ctx(), &self.open.tabs);
            self.act_on_tabs(asks, ui.ctx());
        }
        self.files.title_bar.strip.is_home = self.home.is_open();
        self.files.title_bar.is_covered = self.preferences.is_open();
        let layer = ui.layer_id().id;
        if self.preferences.is_open() {
            page::shows(ui.ctx(), layer);
            self.show_settings(ui, &palette);
            return;
        }
        echo::shows(
            ui.ctx(),
            layer,
            self.home.is_open().then(|| layer.with("Accueil")),
        );
        if self.home.is_open() {
            self.show_home(ui, &palette);
            return;
        }
        if self.open.tabs.history().is_some() {
            self.show_versions(ui, &palette);
            return;
        }
        self.give_view_back();
        if self.show_tidied(ui, &palette) {
            return;
        }
        self.lock_up();
        self.settle_page(ui);
        let banner = self.banner(ui);
        let bare = Bars::new(ui, self.open.session());
        let whole = bare.with_banner(banner.as_ref().map(|banner| banner.height));
        let unkept = self.place_drawer(ui, &whole);
        let whole = whole.with_panel(self.addressing.raises(), self.addressing.covers());
        let bars = self.with_drawer(ui, &whole);
        // Le bandeau du VLAN suivi ne déplace rien : la légende lui laisse la place, et ce que l'on cadre ensuite aussi.
        let followed = self.session().following();
        let band = followed.map(|own| band::Spot::of(ui, own, &bars));
        let is_under = band.is_some_and(|band| band.is_under);
        let (whole, bars) = (whole.with_band(is_under), bars.with_band(is_under));
        // La vue nue ne connaît pas le tiroir : ce qu'il prend à la légende ne la déplace pas.
        let whole = whole.with_legend(self.legend.takes(size.x, 0.0));
        let is_held = self.tools.is_busy() || self.meter.running();
        // La taille et le bandeau déplacent la vue sans menu ni tiroir, jamais celle qu'ils ont fait glisser.
        let shown = self.open.shown();
        self.ports.lift(shown, self.open.session_mut());
        let is_bare = self.drawer.lift(shown, self.open.session_mut());
        let insets = if is_bare { whole } else { bars }.insets();
        self.session_mut().reframe(width, height, insets, is_held);
        if !std::mem::replace(&mut self.fitted, true) {
            // Un message annonce parfois ce schéma : il ne doit rien en cacher.
            let room = f64::from(NOTICE + BETWEEN);
            let spare = if self.notices.is_shown() { room } else { 0.0 };
            self.session_mut().fit_above(insets, spare);
        }
        // La page découverte a été cadrée avant que le bandeau du VLAN suivi y ait sa place : il en cacherait le haut.
        if std::mem::take(&mut self.uncovers) && is_under && self.session().shows_whole() {
            self.session_mut().fit(insets);
        }
        // « Adressage » s'ouvre, se ferme ou change de hauteur : tout le plan se voit encore, s'il se voyait.
        if self.addressing.moves() && self.session().shows_whole() {
            self.session_mut().fit(bars.insets());
        }
        let shakes = self.slide(ui, &bars, &bare);
        let shakes = self.drawer.lay(ui, shown, self.open.session_mut()) || shakes;
        self.ports.lay(self.open.session_mut(), shakes);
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
        self.travel
            .take_if(|travel| !travel.turn(ui, shown, self.open.session_mut()));

        // Le plan arrivé depuis la dernière image se voit dès celle-ci.
        self.compute(ui.ctx());
        let is_asking = self.asks();
        if is_asking && self.tools.is_busy() {
            self.let_go();
        }
        // Un clic hors du champ garde le nom, avant que le plan ne voie ce clic.
        let was_naming = self.rename.is_open();
        let before = self.session().version();
        let named = self.rename.left(ui);
        if was_naming && !self.rename.is_open() {
            self.session_mut().go_to(None, bars.insets());
        }
        if let Some(named) = named {
            self.name(ui, named, &bars);
        }
        self.writing.guard(ui.ctx());
        if let Some(written) = self.writing.left(ui) {
            self.end_note(written, ui.ctx());
            self.session_mut().go_to(None, bars.insets());
        }
        if was_naming && !self.rename.is_open() {
            self.gives_up = self.rename.had_typed() && self.session().version() == before;
        }
        if let Some(typed) = unkept {
            self.write(typed, false, ui.ctx());
        }
        if !is_asking {
            self.page_keys(ui);
            self.type_on(ui);
            self.review_keys(ui, &bars);
            self.addressing_keys(ui, &bars);
        }
        // Un menu ou une question passe avant tout le reste, Échap compris.
        let asks = is_asking || egui::Popup::is_any_open(ui.ctx());
        if !asks && !self.tools.is_busy() {
            self.listen(ui.ctx());
        }
        let shows_ports = self.asked().is_some();
        // Tab reste dans la recherche tant qu'elle a le clavier. Il passerait sinon au menu des ports, où Échap repose le câble.
        let searches = self.keyboard.is_some_and(|(id, _)| self.search.holds(id));
        if shows_ports && !asks && !searches {
            self.ports.turn(ui.ctx());
        }
        let is_writing = self.insert.is_open()
            || self.rename.is_open()
            || self.writing.is_open()
            || self.catalog.has_keyboard(ui.ctx());
        // Le menu « Affichage » reste ouvert pour comparer : annuler et rétablir en font partie.
        // Mais pas pendant une saisie, qui défait d'abord ce qui est tapé.
        let compares = !is_asking
            && display::is_open(ui.ctx())
            && !self.properties.is_typing()
            && !self.vlans.is_typing()
            && !self.relation_bar.is_typing();
        let around = Around {
            insets: bars.insets(),
            locked: self.meter.running(),
            held: asks || is_writing,
            // Échap repose le câble même depuis son menu des ports : il n'est pas un champ comme les autres.
            escapes: asks
                || is_writing
                || self.catalog.is_open()
                || self.search.is_open()
                || self
                    .keyboard
                    .is_some_and(|(id, is_field)| is_field && !self.ports.holds(id) || self.search.holds(id)),
            covered: self.catalog.is_open(),
            ports: shows_ports,
            undoes: compares
                || !asks
                    && (self.ports.is_blank(ui.ctx())
                        || self.relation_bar.is_intact(ui.ctx())
                        || self.properties.is_intact(ui.ctx())
                        || self.vlans.is_intact(ui.ctx())),
            redoes: compares
                || !asks
                    && (self.ports.is_blank(ui.ctx()) && !self.ports.redoes(ui.ctx())
                        || self.relation_bar.is_intact(ui.ctx())
                        || self.properties.is_intact(ui.ctx())
                        || self.vlans.is_intact(ui.ctx())),
            spares: self.keyboard.is_some_and(|(id, _)| {
                self.properties.holds(id)
                    || self.vlans.holds(id)
                    || self.addressing.holds(id)
                    || self.all_relations.holds(id)
            }),
            veiled: is_asking,
            previews: self.insert.ghost().is_some(),
        };
        let asked = self.asked().cloned();
        let swapped = self.swapped();
        self.learn();
        let room = self.room(&bars, true);
        self.session_mut().set_room(room);
        self.session_mut().keep_leads(bars.insets());
        let before = self.session().version();
        let had_line = self.has_line();
        self.insert.calm(ui.ctx());
        let taken = std::mem::take(&mut self.start.places);
        self.canvas.taken = taken;
        self.canvas.numbers = [self.review.places(), self.near.places()].concat();
        let named = self.review.named();
        self.session_mut().always_name(&named);
        self.tools.show_only(self.is_pointed());
        let desk = self.open.desk();
        let effects = self
            .canvas
            .show(ui, desk, &mut self.drawings, &mut self.tools, around);
        let rings = self.ports.rings();
        let is_left = asked.is_some() && self.asked().is_none();
        if self.canvas.pressed || !self.review.is_open() && self.canvas.has_keyboard(ui) {
            self.pointed.clear();
        }
        if self.canvas.pressed {
            self.catalog.close();
            self.insert.close();
            self.review.stay_out();
            self.vlans.stay_out();
            self.addressing.stay_out();
            self.all_relations.stay_out();
        } else if let Some(device) = asked.filter(|_| is_left) {
            // Échap repose le câble, ou ferme le menu qui change un port : le clavier était dedans.
            if let Some((link, side)) = swapped {
                self.leave_swap(ui, &link, side);
            } else if self.session().document().rank(&device).is_some() {
                self.leave_ports(ui, &device, &bars);
            }
            self.ports.close();
        }
        if is_left {
            self.canvas.comes_back(rings);
        }
        if self.carries && self.tools.placing().is_none() {
            self.carries = false;
            if self.session().version() != before {
                self.catalog.close();
            }
        }
        if self.has_line() && !had_line {
            // « Câble branché. », ou ce que l'on vient de noter, ne cache pas la consigne du suivant.
            self.notices.clear();
        }
        for effect in effects {
            self.obey(effect, &bars, asks, ui);
        }
        self.follow(ui, &whole, before);
        self.start_here(ui, &palette, &bars);
        self.mark_review(ui, &palette, &bars);
        self.mark_near(ui, &palette, &bars);
        self.tell_many();

        // Avant les barres : Tab y mène juste après le plan.
        let version = self.session().version();
        if is_asking {
            self.notices.wait(ui);
        } else {
            let armed = self
                .tools
                .placing()
                .filter(|_| !self.carries && !self.catalog.is_open());
            let hint = armed.map(|kind| texts::armed(kind.name));
            let traced = self
                .tools
                .tracing()
                .map(|pattern| area_texts::armed(pattern.kind));
            let hint = hint
                .or(traced)
                .or_else(|| self.tools.writing().map(note_texts::armed));
            // Le menu des ports posé en bas dit déjà où l'on branche : la consigne serait dessous.
            let low = self.ports.low().filter(|_| self.asked().is_some());
            let is_low = low.is_some() || self.asked().is_some() && ports::is_low(ui.max_rect().width());
            let hint = hint.or_else(|| self.tools.cable_hint(self.open.session()).filter(|_| !is_low));
            let hint = hint.or_else(|| self.tools.relation_hint(self.open.session()));
            let bottom = self.clear_of_name(ui, &bars, self.message_bottom(&bars, true));
            let room = ui.max_rect().with_max_x(ui.max_rect().right() - bars.right());
            let bottom = low.map_or(bottom, |top| room.bottom() - top + BETWEEN);
            let room = room.with_max_y(room.bottom() - bottom);
            let (pressed, has_keyboard) = self.notices.show(ui, &palette, Some(version), hint, room);
            self.answer_message(pressed, ui.ctx());
            if pressed == Some(Pressed::Undo) {
                self.act(Action::Undo, &bars, ui);
                if has_keyboard && let Some(entry) = self.session().stops(self.has_line()).current {
                    self.give_keyboard(ui, &entry.id, &bars);
                }
            }
        }
        let (file, mut asks) = (self.file_state(ui.ctx()), Vec::new());
        let holds = (bars.is_tight(), self.review.is_open(), self.session().followed());
        let mut menu = |ui: &mut Ui| bar::top_menu(ui, &palette, &file, holds, &mut asks);
        self.show_title(ui, &palette, true, Some(&mut menu));
        if let Some(banner) = banner
            && let Some(button) = banner.show(ui, &palette, bars.banner_top(), self.files.stands_out(ui))
            && let Some(work) = self.open.shown()
        {
            self.press(button, work, ui.ctx());
        }
        let state = State {
            session: self.open.session(),
            tool: self.tools.tool(),
            adds: self.catalog.is_open() || self.tools.placing().is_some(),
            links: self.tools.cable().is_some(),
            relates: self.tools.relating().is_some(),
            word: self.tools.word(),
            traces: self.tools.tracing().is_some(),
            pattern: self.tools.pattern(),
            writes: self.tools.writing().is_some(),
            note: self.tools.note_kind(),
            reviews: self.review.is_open(),
            leaves_review: std::mem::take(&mut self.leaves_review),
            types: self.properties.is_typing()
                || self.vlans.is_typing()
                || self.relation_bar.is_typing()
                || self.rename.is_typing()
                || self.writing.is_typing(),
            legend: self.legend.is_on(),
            pages: self.pages.is_open(),
            leaves_pages: self.pages.leaves(),
        };
        asks.extend(bars.show(ui, &palette, &state));
        if let Some(band) = band {
            asks.extend(band::show(ui, &palette, self.open.session(), band));
        }
        band::say(ui, self.open.session());
        self.near.say(ui, self.open.shown(), self.open.session());

        if let Some(more) = self.files.title_bar.more(ui.ctx()).filter(|_| bars.is_tight()) {
            let opens = asks.iter().find_map(|ask| match ask {
                Ask::Views(by_key) => Some(*by_key),
                _ => None,
            });
            asks.extend(views::low(ui, &more, &palette, self.open.session(), opens));
        }
        let bottom = ui.max_rect().height() - self.message_bottom(&bars, true);
        let top = bars.under_all() + bars.band();
        let beside = (self.drawer.width() + self.drawer.height() > 0.0).then_some(bars.right());
        self.legend.give_way(size.x, beside);
        self.legend.show(ui, &palette, self.open.session(), top, bottom);
        let legend = Legend::place(ui).filter(|_| self.legend.is_on());
        let covers = Rename::bar_place(ui.ctx()).into_iter().chain(legend);
        self.near.clear_of(ui.ctx(), covers.collect());
        let loupe = self.files.title_bar.loupe();
        if let Some(id) = self.search.show(ui, &palette, loupe, self.open.session()) {
            // On va ailleurs : le menu ouvert ne sert plus, le câble reste en main.
            self.tools.close_ports();
            self.ports.stay();
            if !self.go_to_area(&id, ui.ctx()) && !self.go_to_note(&id, ui.ctx()) {
                self.page_of(&id, ui.ctx());
                self.session_mut().reveal(&id);
            }
            self.search.close();
            // Suppr et les flèches agissent sur lui, pas sur ce qui avait le clavier.
            self.give_keyboard(ui, &id, &bars);
            ui.ctx().request_repaint();
        }
        for ask in asks {
            match ask {
                // Il défait ce qui est tapé, pas le pas d'avant.
                Ask::Do(Action::Undo) if self.gives_up(ui.ctx()) => {}
                Ask::Do(action) => self.act(action, &bars, ui),
                Ask::Import => self.import(ui.ctx()),
                Ask::Export => self.export(ui.ctx()),
                Ask::Pages => self.turn_pages(ui),
                Ask::Versions => self.show_history(ui.ctx()),
                Ask::Review => self.turn_review(ui),
                Ask::Cable(medium) => self.take_cable(ui, medium, &bars),
                Ask::Relation(pick) => self.take_relation(ui, pick, &bars),
                Ask::Relations(how) => self.session_mut().show_relations(how),
                Ask::Area(pick) => self.take_area(ui, pick, &bars),
                Ask::Note(pick) => self.take_note(ui, pick, &bars),
                Ask::Cables => {
                    if self.tools.swaps().is_some() {
                        self.tools.close_ports();
                    }
                    self.cable_bar.close_list(ui.ctx(), None);
                }
                Ask::Arrange(how) => self.arrange(how, ui.ctx()),
                Ask::Tidy(how) => self.tidy(how, ui.ctx()),
                Ask::Legend(is_on) => self.legend.turn(is_on, size.x),
                Ask::Follow(vlan) => self.session_mut().follow(vlan),
                Ask::Vlans => self.open_vlans(ui),
                Ask::Addressing => self.open_addressing(ui),
                // Il vient de s'ouvrir.
                Ask::Views(_) => {}
                Ask::View(setting) => {
                    if let Err(refused) = self.session_mut().play(&Command::SetView(setting)) {
                        self.refuse(&refused, ui.ctx());
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        if self.measures {
            self.panel(ui, &palette, bars.top() - EDGE + BETWEEN);
        }
        let usual = self.message_bottom(&bars, true);
        let before = self.clear_of_name(ui, &bars, usual);
        self.naming(ui, &palette, &bars);
        if self.clear_of_name(ui, &bars, usual) != before {
            ui.ctx().request_repaint();
        }
        self.show_properties(ui, &palette, &bars);
        self.show_review(ui, &palette, &bars);
        self.show_vlans(ui, &palette);
        self.show_addressing(ui, &palette, &bars);
        self.show_all_relations(ui, &palette, &bars);
        self.adding(ui, &palette, &bars);
        self.linking(ui, &palette, &bars);
        self.show_pages(ui, &palette);
        if let Some(pick) = self.menu.show(ui, &palette, self.open.session()) {
            let target = self.menu.target().to_vec();
            self.session_mut().select_only(target);
            input::spend_enter(ui.ctx());
            match pick {
                Choice::Do(action) => self.act(action, &bars, ui),
                Choice::Arrange(how) => self.arrange(how, ui.ctx()),
                Choice::Also(on) => self.show_also(on, ui.ctx()),
                Choice::Erase => self.erase(ui.ctx()),
                Choice::Content => self.choose_content(ui.ctx()),
                Choice::LockAreas(locked) => self.set_areas(AreaSetting::Locked(locked), ui.ctx()),
                Choice::NoteKind(kind) => self.set_note_kind(kind, ui.ctx()),
            }
            self.linking(ui, &palette, &bars);
        }
        self.wait_for_tidying(ui, &palette, &bars);
        self.show_asking(ui, &palette);
        let focused = ui.memory(|memory| memory.focused());
        let focused = focused.filter(|_| !self.canvas.has_keyboard(ui));
        self.keyboard = focused.map(|id| (id, ui.ctx().text_edit_focused()));
        // Ce qui vient de changer se calcule et part vers le disque sans attendre l'image suivante.
        self.compute(ui.ctx());
        self.turn_again(ui.ctx());
    }

    /// Les barres avec le tiroir, puis la légende s'il lui laisse la place. `whole` : sans eux.
    fn with_drawer(&self, ui: &Ui, whole: &Bars) -> Bars {
        let bars = whole.with_drawer(ui, self.drawer.width());
        let legend = self.legend.takes(ui.max_rect().width(), bars.right());
        bars.with_drawer_below(self.drawer.height()).with_legend(legend)
    }

    /// Où se pose un message, au-dessus du bord. `stays` : le catalogue reste ouvert, et le message passe au-dessus de lui.
    fn message_bottom(&self, bars: &Bars, stays: bool) -> f32 {
        if self.addressing.covers() {
            // Au-dessus de sa réserve, qui reste à lire.
            return LOW;
        }
        if stays && self.catalog.is_open() {
            bars.bottom() - EDGE + BETWEEN + self.catalog.height() + BETWEEN
        } else {
            bars.bottom()
        }
    }

    /// Où se pose un message pour laisser à découvert le nom qui s'écrit, et l'équipement s'il y a la place. `bottom` : sa place
    /// d'habitude, au-dessus du bord.
    fn clear_of_name(&self, ui: &Ui, bars: &Bars, bottom: f32) -> f32 {
        let said = ui.memory(|memory| memory.area_rect(Id::unique("Message")));
        // Celle d'une zone reste là où elle est : c'est le message qui s'écarte.
        let bar = self.writing.place().or_else(|| self.rename.area_place());
        let bar = bar.map(|place| (None, place));
        let name = self.rename.place().map(|(device, place)| (Some(device), place));
        let Some(((device, name), said)) = bar.or(name).zip(said) else {
            return bottom;
        };
        let (all, size) = (ui.max_rect(), said.size());
        let corner = pos2(
            all.center().x - (bars.right() + size.x) / 2.0,
            all.bottom() - bottom - size.y,
        );
        if !Rect::from_min_size(corner, size).intersects(name) {
            return bottom;
        }
        let place = device.and_then(|device| self.session().place(device));
        let device = place.map_or(name.top(), |place| all.top() + place.min.y as f32);
        let fits = |top: &f32| top - BETWEEN - size.y >= all.top() + bars.top();
        let top = Some(name.top().min(device)).filter(fits).unwrap_or(name.top());
        all.bottom() - top + BETWEEN
    }

    /// Le menu des ports ou le catalogue est ouvert et aucun champ n'a le clavier : ce qui se tape est une recherche.
    fn listen(&mut self, ctx: &Context) {
        let types = |event: &egui::Event| matches!(event, egui::Event::Text(text) if !text.trim().is_empty());
        if ctx.text_edit_focused() || !ctx.input(|input| input.events.iter().any(types)) {
            return;
        }
        if self.ports.is_open() {
            self.ports.take_keyboard(true);
        } else if self.catalog.is_open() && !self.catalog.has_keyboard(ctx) {
            self.catalog.take_keyboard();
        }
    }

    /// Ce que les barres, le catalogue et un message laissent voir du plan.
    fn room(&self, bars: &Bars, stays: bool) -> Insets {
        let above = NOTICE + BETWEEN / 2.0;
        Insets {
            left: f64::from(EDGE + bars.left()),
            right: f64::from(EDGE + bars.right()),
            top: f64::from(bars.top() - EDGE + BETWEEN / 2.0),
            bottom: f64::from(self.message_bottom(bars, stays) + above),
        }
    }

    /// Reçoit le plan calculé, et lance le suivant. Un calcul qui échoue ne ferme rien : l'ancien plan reste, et on peut annuler.
    fn compute(&mut self, ctx: &Context) {
        let session = self.open.session_mut();
        if self.worker.update(ctx, session) {
            let version = session.version();
            // Après « Annuler » ou « Rétablir », ce qui a échoué n'est pas la dernière action : l'annuler déferait autre chose.
            let is_new = session.can_undo() && !session.can_redo();
            let notice = Notice {
                before: "",
                name: None,
                text: "Le plan ne peut pas se redessiner avec ce changement.".to_owned(),
                undoes: is_new.then_some(version),
                removes: is_new,
            };
            self.notices.say(notice, version);
            ctx.request_repaint();
        }
        // Fermé trop vite, un schéma garde l'ancien plan. Si le calcul échoue, l'accueil montre encore celui-là.
        let behind = &mut self.behind;
        match self
            .open
            .tabs
            .closed_undrawn(|version| behind.has_failed(version))
        {
            Some(closed) => _ = behind.update(ctx, closed),
            None => behind.rest(),
        }
    }

    /// Prépare les dessins des types arrivés dans le document.
    fn learn(&mut self) {
        let version = self.session().version();
        if self.drawn.replace(version) != Some(version) {
            let devices = self.open.session().document().devices();
            self.drawings.learn(devices.iter().map(|device| &*device.kind));
        }
    }

    /// L'équipement qui montre ses ports.
    fn asked(&self) -> Option<&ObjectId> {
        self.tools.asks().map(|(device, _)| device)
    }

    /// Fait une action de la table, pour un bouton ou un menu.
    fn act(&mut self, action: Action, bars: &Bars, ui: &Ui) {
        if action.is_for_files() {
            self.act_on_files(action, ui.ctx());
            return;
        }
        // Un lecteur d'écran appuie sans quitter le champ.
        self.keep_field(ui.ctx());
        self.keep_note(ui.ctx());
        if matches!(
            action,
            Action::Connect | Action::Relate | Action::Area | Action::Text
        ) {
            self.notices.clear();
        }
        let (session, clipboard) = self.open.desk();
        let effect = self.tools.act(action, session, clipboard);
        self.obey(effect, bars, false, ui);
        ui.ctx().request_repaint();
    }

    /// Montre un message.
    fn say(&mut self, notice: Notice) {
        let version = self.session().version();
        self.notices.say(notice, version);
    }

    /// Dit pourquoi une action est refusée.
    fn refuse(&mut self, refused: &Refused, ctx: &egui::Context) {
        match self.open.shown() {
            Some(work) if *refused == Refused::ReadOnly => self.stay_locked(work, ctx),
            _ => self.say(texts::refused(refused)),
        }
    }

    /// Range les équipements choisis, et dit ce qui en est.
    fn arrange(&mut self, how: Arrange, ctx: &egui::Context) {
        let session = self.session_mut();
        let chosen = session.selection().to_vec();
        match arrange::play(session, chosen, how) {
            Ok(notice) => self.say(notice),
            Err(refused) => self.refuse(&refused, ctx),
        }
        ctx.request_repaint();
    }

    /// Donne le clavier à un objet du plan.
    fn give_keyboard(&mut self, ui: &Ui, id: &ObjectId, bars: &Bars) {
        let session = self.open.session_mut();
        self.canvas.give_keyboard(ui, session, id, bars.insets());
    }

    /// Ferme le menu des ports et rend le clavier à cet équipement. Le plan revient toujours d'où il a glissé ; si le cadre du clavier se
    /// montre et que l'équipement ne s'y voit pas en entier, il bouge ensuite juste assez.
    fn leave_ports(&mut self, ui: &Ui, id: &ObjectId, bars: &Bars) {
        let (work, rings, insets) = (self.open.shown(), self.ports.rings(), bars.insets());
        // Jusqu'aux barres, sans la marge que laisse un plan que l'on déplace.
        let edge = f64::from(EDGE);
        let seen = Insets {
            left: insets.left - 2.0 * edge,
            right: insets.right - 2.0 * edge,
            top: insets.top - edge,
            bottom: insets.bottom - edge,
        };
        self.ports.close_to(work, self.open.session_mut(), |session| {
            if rings && !session.sees(id, seen) {
                session.go_to(Some(id), insets);
            } else {
                session.hold(id);
            }
        });
        self.canvas.take_keyboard(ui, id);
    }

    /// Le câble dont un bout change de port, et ce bout.
    fn swapped(&self) -> Option<(ObjectId, Side)> {
        self.tools.swaps().map(|(link, side)| (link.clone(), side))
    }

    /// Ferme le menu qui changeait un port, et rend le clavier au bouton d'où il vient ; ou au câble, si sa barre ne se voit pas.
    fn leave_swap(&mut self, ui: &Ui, link: &ObjectId, side: Side) {
        let rings = self.ports.rings();
        self.ports.close();
        if self.properties.back_to_port(link, side) {
            return;
        }
        if !self.cable_bar.take_keyboard(ui, (link, side), rings) && self.session().link(link).is_some() {
            self.session_mut().hold(link);
            self.canvas.take_keyboard(ui, link);
        }
    }

    /// Fait ce que demandent les outils. `asks` : un menu ou une question était ouvert, et Échap est pour lui.
    fn obey(&mut self, effect: Effect, bars: &Bars, asks: bool, ui: &Ui) {
        let ctx = ui.ctx();
        match effect {
            Effect::None | Effect::Taken => {}
            Effect::Say(notice) => self.say(notice),
            Effect::Copied { text, notice } => {
                // Sans texte dans le presse-papiers, egui ne dirait pas que l'on demande à coller.
                ctx.copy_text(text);
                self.say(notice);
            }
            Effect::Insert(here) => {
                self.catalog.close();
                self.tools.disarm(self.open.session_mut());
                let from = self.session().start().map(|device| device.id.clone());
                self.insert
                    .open(here, from.or_else(|| self.ringed(ui)), typed(ctx));
                ctx.request_repaint();
            }
            Effect::Write(pen) => self.begin_note(ctx, pen, String::new()),
            Effect::Rename(id) if self.name_area(ui, &id, bars) || self.write_note(ctx, &id, bars) => {}
            Effect::Rename(id) => {
                let device = self.session().document().device(&id);
                if let Some(name) = device.map(|device| device.name.clone()) {
                    self.catalog.close();
                    self.insert.close();
                    self.session_mut().go_to(Some(&id), bars.insets());
                    if let Some(named) = self.rename.open(ctx, &id, &name) {
                        self.name(ui, named, bars);
                    }
                    ctx.request_repaint();
                }
            }
            Effect::Window(Action::Add) => {
                self.insert.close();
                if self.catalog.is_open() {
                    self.catalog.close();
                } else {
                    self.catalog.open(typed(ctx));
                }
                ctx.request_repaint();
            }
            Effect::Menu { at } => {
                let at = ui.max_rect().min + vec2(at.x as f32, at.y as f32);
                self.menu.open(at, self.open.session());
                ctx.request_repaint();
            }
            Effect::Window(Action::Properties) => self.open_properties(ui, bars),
            Effect::Go(way) => self.follow_exit(&way, bars, ui),
            Effect::Window(action @ (Action::PreviousPage | Action::NextPage)) => {
                self.next_page(action == Action::NextPage, ui.ctx());
            }
            Effect::Window(Action::Bundle) => self.ask_to_unite(ui, bars),
            Effect::Window(Action::Fit) => self.session_mut().fit(bars.insets()),
            Effect::Window(Action::Find) => self.find(ctx, ""),
            Effect::Window(Action::Present) => self.present(ctx),
            Effect::Window(Action::Neighbours) => self.turn_near(ui, bars),
            Effect::Window(Action::Legend) => {
                let turns = !self.legend.is_on();
                self.legend.turn(turns, ui.max_rect().width());
                ctx.request_repaint();
            }
            Effect::Window(Action::Measures) if self.asks() => {}
            Effect::Window(Action::Measures) => self.measures = !self.measures,
            Effect::Window(Action::Cancel) if asks => {}
            Effect::Window(Action::Cancel) => {
                // Un appui, un effet : le plus proche. Un bouton disparu depuis n'avait plus le clavier.
                let keyboard = self.keyboard.filter(|(id, _)| ctx.read_response(*id).is_some());
                let elsewhere = keyboard.filter(|(id, _)| !self.catalog.holds(*id));
                let is_in_field = elsewhere.is_some_and(|(id, is_field)| is_field || self.search.holds(id));
                if self.drop_note(ui, bars) {
                    // Rien d'autre ne se ferme.
                } else if let Some(device) = self.rename.close() {
                    self.give_keyboard(ui, &device, bars);
                } else if self.insert.close() {
                    ctx.request_repaint();
                } else if self.meter.running() {
                    self.finish(false);
                } else if elsewhere.is_some_and(|(id, _)| self.review.holds(id)) {
                    self.close_review(ui, true, bars);
                } else if let Some((id, _)) = elsewhere.filter(|(id, _)| self.vlans.holds(*id)) {
                    if !self.vlans.revert(id) {
                        self.close_vlans(ui, true);
                    }
                    ctx.request_repaint();
                } else if let Some((id, _)) = elsewhere.filter(|(id, _)| self.addressing.holds(*id)) {
                    self.escape_addressing(ui, Some(id));
                } else if let Some((id, _)) = elsewhere.filter(|(id, _)| self.all_relations.holds(*id)) {
                    if !self.all_relations.revert(id) {
                        self.close_relations(ui, true);
                    }
                    ctx.request_repaint();
                } else if elsewhere.is_some_and(|(id, _)| self.relation_bar.holds(id)) {
                    // Le nom qui se tapait s'en va, et le clavier revient à la relation.
                    self.relation_bar.give_up();
                    self.leave_properties(ui, true);
                    ctx.request_repaint();
                } else if elsewhere.is_some_and(|(id, _)| self.properties.holds(id)) {
                    if !self.properties.revert() {
                        self.close_properties(ui, true);
                    }
                    ctx.request_repaint();
                } else if !is_in_field && self.cable_bar.close_list(ctx, keyboard.map(|(id, _)| id)) {
                    // Les câbles restent choisis.
                } else if !is_in_field && self.search.close() {
                    // Le clavier était ailleurs : il y reste, et rien d'autre ne se ferme.
                    if let Some((id, _)) = keyboard {
                        ctx.memory_mut(|memory| memory.request_focus(id));
                    }
                } else if elsewhere.is_some() {
                    // egui vient de reprendre le clavier. Quitter un champ, ou un résultat, ferme aussi la recherche.
                    if is_in_field {
                        self.search.close();
                    }
                } else if !self.catalog.escape() && !self.tools.disarm(self.open.session_mut()) {
                    if self.review.room().is_some() {
                        self.close_review(ui, true, bars);
                    } else if self.vlans.room().is_some() {
                        self.close_vlans(ui, false);
                    } else if self.addressing.is_shown() {
                        self.escape_addressing(ui, None);
                    } else if self.all_relations.room().is_some() {
                        self.close_relations(ui, false);
                    } else if self.properties.is_shown() {
                        self.properties.close();
                        ctx.request_repaint();
                    } else {
                        self.session_mut().select(None);
                    }
                }
            }
            // Les autres actions, les outils les font eux-mêmes.
            Effect::Window(_) => {}
            Effect::Failed(refused) => self.refuse(&refused, ui.ctx()),
        }
    }

    /// Garde un nom, ou dit pourquoi il est refusé.
    fn name(&mut self, ui: &Ui, named: Named, bars: &Bars) {
        let Named { device, name, then } = named;
        let command = self.naming_of(&device, name);
        match self.session_mut().play(&command) {
            Ok(report) => {
                self.rename.close();
                // Le nouveau nom d'une zone se lit sur le plan et dans sa petite barre : un message la couvrirait pour rien.
                let known = self.session().document().device(&device);
                if let Some(device) = known.filter(|_| report.is_some()) {
                    let notice = texts::renamed(&device.name);
                    self.say(notice);
                }
            }
            Err(refused) if then != Then::Leave && refused != Refused::ReadOnly => {
                self.rename.refuse(texts::refused(&refused).to_string());
                return;
            }
            Err(refused) => {
                self.rename.close();
                self.refuse(&refused, ui.ctx());
            }
        }
        match then {
            Then::Leave => {}
            Then::Back => self.give_keyboard(ui, &device, bars),
            Then::Next { forward } => {
                let next = self.session().next_device(&device, forward);
                match next {
                    Some(next) => {
                        self.session_mut().select(Some(next.clone()));
                        self.obey(Effect::Rename(next), bars, false, ui);
                    }
                    None => self.give_keyboard(ui, &device, bars),
                }
            }
        }
        ui.ctx().request_repaint();
    }

    /// Vrai si ce qui est choisi l'est par la revue.
    fn is_pointed(&self) -> bool {
        !self.pointed.is_empty() && self.session().selection() == self.pointed
    }

    /// La petite barre de l'équipement choisi, et le nom qui s'écrit sur le plan.
    fn naming(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let all = ui.max_rect();
        self.show_note(ui, palette, bars);
        // Le plan glisse encore pour le tiroir ou la revue : la petite barre changerait de place en route.
        let has_drawer = self.side_room().is_some();
        let slides = (has_drawer && !self.rename.is_open() && self.drawer.slid().1 != egui::Vec2::ZERO)
            || self.travel.is_some();
        let is_free = !(slides
            || self.tools.is_busy()
            || self.has_hands()
            || self.rename.is_on_plan()
            || self.writing.is_open()
            || self.catalog.is_open()
            || self.insert.is_open()
            || self.drawer.height() > 0.0
            || self.addressing.covers()
            || self.is_pointed() && !self.rename.is_open()
            || self.meter.running());
        let small = if self.properties.is_shown() {
            Small::Discreet
        } else if self.properties.is_coming() {
            Small::Usual
        } else {
            Small::Offers
        };
        let session = self.open.session();
        let (mut asked, mut change, mut area) = (None, None, None);
        let free = between(all, bars);
        if is_free {
            let open = self.tools.swaps().map(|(_, side)| (side, self.ports.cuts_bar()));
            change = self.cable_bar.show(ui, palette, session, (all.min, free), open);
        }
        self.show_relation_bar(ui, palette, bars, is_free);
        let session = self.open.session();
        // Un équipement que l'on regarde seulement n'a pas la sienne : tout ce qu'elle a modifie.
        let is_free = is_free && self.tools.tracing().is_none() && self.tools.writing().is_none();
        self.rename.hide_area();
        let note = if is_free && session.changes() {
            self.rename.note_bar(ui, palette, session, (all.min, free))
        } else {
            None
        };
        let own = if is_free && session.changes() {
            self.rename.area_bar(ui, palette, session, (all.min, free))
        } else {
            None
        };
        let named = if let Some((named, change)) = own {
            area = change;
            named
        } else if is_free && session.changes() {
            let bar = self.rename.bar(ui, palette, session, (all.min, free), small);
            bar.and_then(|(named, action)| {
                asked = action;
                named
            })
        } else {
            self.rename.show(ui, palette, session, all.min)
        };
        // Un lecteur d'écran clique sans toucher au champ : le nom se garde, comme pour un clic ailleurs.
        let presses = asked.is_some() || area.is_some();
        let named = match named {
            None if presses => self.rename.leave(ui.ctx(), 0),
            named => named,
        };
        if let Some(named) = named.or_else(|| self.rename.sweep(ui.ctx())) {
            self.name(ui, named, bars);
        }
        if let Some(action) = asked {
            self.act(action, bars, ui);
        }
        if let Some(change) = area {
            self.change_area(ui, change, bars);
        }
        if let Some(Some(change)) = note {
            self.change_note(ui, change, bars);
        }
        match change {
            None => {}
            Some(Change::Remove) => self.act(Action::Delete, bars, ui),
            Some(Change::Leave) => self.tools.close_ports(),
            Some(Change::Port(link, side)) => {
                self.notices.clear();
                let effect = self.tools.swap_port(&link, side, self.open.session_mut());
                self.obey(effect, bars, false, ui);
                ui.ctx().request_repaint();
            }
            Some(Change::Set(setting)) => {
                self.tools.close_ports();
                let objects = self.session().selection().to_vec();
                let command = Command::SetLink { objects, setting };
                if let Err(refused) = self.session_mut().play(&command) {
                    self.refuse(&refused, ui.ctx());
                }
                ui.ctx().request_repaint();
            }
        }
    }

    /// Prend un câble en main, depuis le menu des câbles. Choisi au clavier, le clavier va au plan : Tab y mène au premier
    /// équipement, Entrée montre ses ports.
    fn take_cable(&mut self, ui: &Ui, medium: Option<Medium>, bars: &Bars) {
        self.keep_typing(ui.ctx());
        self.put_away();
        self.notices.clear();
        self.tools.take_cable(medium, self.open.session_mut());
        let by_mouse = ui.input(|input| input.pointer.any_released());
        let entry = self.session().stops(true).current;
        if let Some(entry) = entry.filter(|_| !by_mouse) {
            self.give_keyboard(ui, &entry.id, bars);
        }
    }

    /// Le menu des ports de l'équipement que vise le câble en main, ou du bout qui change de port, et le plan qui glisse pour lui.
    fn linking(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        self.choose_port(ui, palette, bars);
        let work = self.open.shown();
        self.ports.turn_plan(ui, work, self.open.session_mut());
    }

    fn choose_port(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        let session = self.open.session();
        let swapped = self.swapped();
        if let Some((link, _)) = &swapped
            && session.link(link).is_none()
        {
            // Son câble n'est plus là.
            self.tools.close_ports();
        }
        let shown = self.tools.asks().and_then(|(id, menu)| {
            let device = session.document().device(id)?;
            Some((device, menu, plug::places(session, id, ui.max_rect().min)?))
        });
        let Some((device, menu, (icon, text))) = shown else {
            self.ports.close();
            return;
        };
        if self.ports.is_open() && self.canvas.has_keyboard(ui) {
            // Tant que le menu est ouvert, le plan ne garde pas le clavier.
            self.ports.take_keyboard(false);
        }
        let all = ui.max_rect();
        let mut free = between(all, bars);
        // La consigne, ou un message, reste lisible dessous. Sur deux lignes, il est plus haut.
        let said = ui.memory(|memory| memory.area_rect(Id::unique("Message")));
        free.max.y -= said.map_or(NOTICE, |said| said.height().max(NOTICE)) + BETWEEN;
        let message = self.notices.place().map_or(0.0, |place| place.height() + BETWEEN);
        let near = ports::Near {
            icon,
            text,
            other: plug::facing(ui, free.top(), session, &self.tools),
            bar: swapped.as_ref().and_then(|_| self.cable_bar.place()),
            free,
            all,
            message,
            slid: self.ports.slid(self.open.shown(), session.view()),
        };
        let id = device.id.clone();
        let title = if swapped.is_some() {
            texts::change_port(&device.name)
        } else {
            texts::plug_on(&device.name)
        };
        let pick = self.ports.show(ui, palette, (device, &title), menu, &near);
        self.tools.light(self.ports.active());
        let Some((pick, by_mouse)) = pick else {
            return;
        };
        ui.ctx().request_repaint();
        match pick {
            ports::Pick::Close => self.tools.close_ports(),
            ports::Pick::Plug(port) => {
                self.notices.clear();
                let effect = self.tools.plug(port, self.open.session_mut());
                self.obey(effect, bars, false, ui);
            }
        }
        if self.asked().is_some() {
            // Refusé, ou l'autre équipement montre ses ports à son tour.
            return;
        }
        let rings = self.ports.rings();
        if by_mouse {
            self.ports.close();
            ui.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        } else if let Some((link, side)) = swapped {
            self.leave_swap(ui, &link, side);
        } else {
            // À l'équipement, même une fois le câble branché : C puis Entrée en tirent un autre.
            self.leave_ports(ui, &id, bars);
        }
        self.canvas.comes_back(rings);
    }

    /// Le catalogue, la ligne « / », et la tuile qui glisse vers le plan.
    fn adding(&mut self, ui: &Ui, palette: &Palette, bars: &Bars) {
        if !(self.catalog.is_open() || self.insert.is_open() || self.carries) {
            return;
        }
        let all = || catalog::all().iter().map(|kind| kind.key);
        let tiles = self.tiles.get_or_insert_with(|| Drawings::new(all()));
        let density = f64::from(ui.ctx().pixels_per_point());
        let (large, small) = TILES;
        tiles.begin([large, small, large].map(|side| side * density), false);
        let armed = self.tools.placing();
        let bottom = bars.bottom() - EDGE + BETWEEN;
        let top = bars.top() - EDGE;
        let pick = self
            .catalog
            .show(ui, palette, (top, bottom, bars.right()), armed, tiles);
        let had_ghost = self.insert.ghost().is_some();
        let inserted = self.insert.show(ui, palette, self.open.session(), tiles);
        if self.insert.ghost().is_some() != had_ghost {
            // Les poignées s'effacent sous l'aperçu, et reviennent après lui.
            ui.ctx().request_repaint();
        }
        if let Some(ghost) = self.insert.ghost() {
            ghost.show(ui, palette, self.open.session(), &mut self.drawings);
        }
        if let Some(kind) = armed.filter(|_| self.carries && self.tools.preview().is_none())
            && let Some(at) = ui.input(|input| input.pointer.latest_pos())
        {
            let layer = LayerId::new(Order::Tooltip, Id::unique("Tuile"));
            let painter = ui.ctx().layer_painter(layer);
            tiles.paint(&painter, kind.key, at, TILES.0 as f32);
        }
        if tiles.late() {
            ui.ctx().request_repaint();
        }
        match pick {
            None => {}
            Some(Pick::Arm(kind)) => {
                if self.tools.arm(kind, self.open.session_mut()) {
                    self.catalog.close();
                    self.notices.clear();
                }
            }
            Some(Pick::Carry(kind)) => {
                self.tools.carry(kind, self.open.session_mut());
                self.notices.clear();
                self.carries = true;
            }
            Some(Pick::Pose { kind, stays }) => self.pose(ui, kind, None, stays, bars),
        }
        let is_done = pick.is_some() || inserted.is_some();
        match inserted {
            Some(Wanted {
                kind,
                at,
                from: Some(from),
            }) => {
                let pose = |tools: &mut Tools, session: &mut _| tools.attach(kind, at, &from, session);
                self.pose_with(ui, pose, false, bars);
            }
            Some(Wanted { kind, at, from: None }) => self.pose(ui, kind, at, false, bars),
            None => {}
        }
        if is_done {
            ui.ctx().request_repaint();
        }
    }

    /// Pose un équipement sans passer par le pointeur. Sauf si le catalogue reste ouvert, le clavier va à l'équipement posé.
    fn pose(&mut self, ui: &Ui, kind: &'static DeviceKind, at: Option<Point>, stays: bool, bars: &Bars) {
        let pose = |tools: &mut Tools, session: &mut _| tools.pose(kind, at, session);
        self.pose_with(ui, pose, stays, bars);
    }

    fn pose_with(
        &mut self,
        ui: &Ui,
        pose: impl FnOnce(&mut Tools, &mut Session) -> Effect,
        stays: bool,
        bars: &Bars,
    ) {
        self.tools.disarm(self.open.session_mut());
        let room = self.room(bars, stays);
        self.session_mut().set_room(room);
        self.session_mut().keep_leads(bars.insets());
        let effect = pose(&mut self.tools, self.open.session_mut());
        let is_done = !matches!(effect, Effect::Failed(_));
        self.obey(effect, bars, false, ui);
        if !is_done || stays {
            return;
        }
        self.catalog.close();
        if let Some(id) = self.session().selected().map(|device| device.id.clone()) {
            self.give_keyboard(ui, &id, bars);
        }
    }

    /// L'équipement qu'entoure le cadre du clavier, si rien n'est choisi : Tab l'a désigné.
    fn ringed(&self, ui: &Ui) -> Option<ObjectId> {
        let session = self.open.session();
        let id = session.current().filter(|_| self.canvas.rings(ui));
        let id = id.filter(|id| session.selection().is_empty() && session.sheet().device(id).is_some());
        id.cloned()
    }

    /// Ce qui se lit sur un schéma vide.
    fn start_here(&mut self, ui: &mut Ui, palette: &Palette, bars: &Bars) {
        let sheet = self.session().sheet();
        let is_empty = sheet.devices().is_empty() && sheet.areas().is_empty() && sheet.notes().is_empty();
        if !is_empty || self.writing.is_open() || !self.session().changes() {
            return;
        }
        let (width, size, below) = START;
        let mut all = ui.max_rect();
        all.max.x -= bars.right();
        // La légende est sur le plan : l'invite se pose à côté.
        all.min.x += bars.left();
        let width = width.min(all.width() - 4.0 * EDGE);
        let text = Keyed::new(ui.painter(), START_TEXT, size, width, Align::Center);
        let at = pos2(all.center().x, all.top() + bars.top() + below);
        let place = Rect::from_min_size(at - vec2(width / 2.0, 0.0), vec2(width, text.size().y));
        let ground = place.expand2(vec2(8.0, 6.0));
        ui.painter().rect_filled(ground, 0, theme::background(ui.ctx()));
        text.paint(ui.painter(), palette, at, palette.ink);
        let node = ui.interact(place, ui.scope_id().with("début"), Sense::hover());
        let spoken = START_TEXT.replace("  `/`  ", " / ");
        node.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        // Avec quelque chose en main, tout le plan est à prendre.
        let has_hands =
            self.tools.is_busy() || self.has_hands() || self.catalog.is_open() || self.insert.is_open();
        if has_hands {
            return;
        }
        let room = (ground.bottom() + 8.0 - all.top(), bars.bottom());
        let start = &mut self.start;
        let asked = start.show(ui, palette, all, room);
        let Some(asked) = asked else { return };
        ui.ctx().request_repaint();
        match asked {
            start::Ask::Model(sample) => self.start_from(sample, ui.ctx()),
            start::Ask::Open => self.act_on_files(Action::Open, ui.ctx()),
            start::Ask::Import => self.import(ui.ctx()),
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
        let (mut start, mut opened) = (false, None);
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
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Mesures").font(strong(TEXT)));
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            for (sample, text) in
                                Sample::GENERATED.into_iter().zip(["50", "500", "2 000"]).rev()
                            {
                                let button = Button::text(sample.name(), Look::Framed).shows(text).small();
                                let button = button.tip("Ouvrir ce réseau d'essai");
                                if button.enabled(!self.meter.running()).show(ui, palette).clicked() {
                                    opened = Some(sample);
                                }
                            }
                        });
                    });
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
        if let Some(sample) = opened {
            self.start_from(sample, ui.ctx());
        }
        if start {
            // Les flèches tenues ou un geste n'ont plus cours : l'essai mène la vue.
            self.let_go();
            self.put_away();
            self.tools.disarm(self.open.session_mut());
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

/// Ce que les barres laissent du plan.
fn between(all: Rect, bars: &Bars) -> Rect {
    Rect::from_min_max(
        pos2(all.left() + EDGE + bars.left(), all.top() + bars.top()),
        pos2(all.right() - EDGE - bars.right(), all.bottom() - bars.bottom()),
    )
}

/// Ce qui est tapé et que personne n'a encore pris, pour un champ qui s'ouvre.
fn typed(ctx: &Context) -> String {
    let mut typed = String::new();
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let egui::Event::Text(text) = event else {
                return true;
            };
            typed.push_str(text);
            false
        });
    });
    typed
}

/// Termine un déplacement en cours, ou pose la tuile qui glisse, comme si tout se relâchait : cela compte alors parmi les
/// changements. Un échec remet tout en place, et il n'y a rien à perdre.
fn drop_objects(ctx: &Context, tools: &mut Tools, (session, clipboard): (&mut Session, &mut Clipboard)) {
    let carries = tools.is_busy() && tools.preview().is_some();
    if session.dragged().is_none() && !carries {
        return;
    }
    let tick = Input::Tick {
        seconds: 0.0,
        mods: input::mods(ctx.input(|input| input.modifiers)),
        buttons: Buttons::default(),
    };
    let _ = tools.handle(tick, session, clipboard);
    for arrow in Arrow::ALL {
        let _ = tools.handle(Input::KeyUp(Key::Arrow(arrow)), session, clipboard);
    }
}

fn drawings(document: &Document) -> Drawings {
    Drawings::new(document.devices().iter().map(|device| &*device.kind))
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

    fn raw_input_hook(&mut self, _: &Context, input: &mut egui::RawInput) {
        self.pace(&mut input.events);
    }

    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.turn(ctx);
        self.come(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        #[cfg(windows)]
        self.native.update(ui.ctx(), frame);
        #[cfg(windows)]
        self.native.hears(ui.ctx(), &mut self.files.title_bar);
        self.stand_over(frame);
        self.show(ui, frame.info().cpu_usage);
        #[cfg(windows)]
        self.native.answers(ui.ctx(), &mut self.files.title_bar);
    }

    fn on_exit(&mut self) {
        #[cfg(windows)]
        self.native.leave();
        self.leave_files();
    }
}
