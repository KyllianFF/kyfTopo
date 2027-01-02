//! Le tiroir des propriétés (planches 1A, 1D, 2C et 2G) : quand il s'ouvre, ce qu'il suit, et ce qui s'y tape.
//!
//! Il est de côté, ou en bas d'une fenêtre étroite. Il ne lit que [`kyf_app::details`] et ne change rien lui-même : l'application joue ce
//! qu'il demande. Une saisie est liée à son schéma, à son équipement et à son champ : elle ne s'écrit nulle part ailleurs.

mod addresses;
pub mod all;
mod bundles;
mod cable;
mod front;
mod grant;
mod guard;
mod head;
mod inventory;
mod opened;
pub mod panel;
pub(crate) mod pieces;
mod port_fields;
mod port_row;
mod ports;
pub mod related;
mod relation;
mod spare;
mod union;
mod vlan_filter;
pub mod vlans;
mod voice;
mod wires;

pub use cable::Deed;

use crate::bar::Bars;
use crate::drawer::{self, Room};
use crate::drawings::Drawings;
use crate::input;
use crate::widgets::{catch_up_in, enter_field_in};
use eframe::egui::{Context, Event, Id, Key, Pos2, Rect, Ui, Vec2, vec2};
use kyf_app::Command;
use kyf_app::addressing::Offer;
use kyf_app::details::{ACCESS_FOR, Field as Entry, TRUNK_FOR};
use kyf_app::files::Work;
use kyf_app::model::{DeviceSize, ObjectId, one_line};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action, Chord};
use std::collections::HashSet;

/// Sa hauteur, en bas, quand plusieurs objets sont choisis : l'en-tête et une phrase.
const SHORT: f32 = 98.0;
/// Entre le tiroir et l'équipement qu'il montre.
const AIR: f32 = 24.0;
/// Un clic qui va plus loin est un glissement, en pixels.
const STILL: f32 = 3.0;

/// Un onglet du tiroir.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    General,
    Ports,
    Network,
    Inventory,
}

impl Tab {
    const ALL: [Self; 4] = [Self::General, Self::Ports, Self::Network, Self::Inventory];

    fn name(self) -> &'static str {
        match self {
            Self::General => "Général",
            Self::Ports => "Ports",
            Self::Network => "Réseau",
            Self::Inventory => "Inventaire",
        }
    }

    /// Le suivant, ou le précédent. Lui-même s'il n'y en a pas.
    fn beside(self, forward: bool) -> Self {
        let all = Self::ALL.into_iter();
        let found = if forward {
            all.skip_while(|tab| *tab != self).nth(1)
        } else {
            all.take_while(|tab| *tab != self).last()
        };
        found.unwrap_or(self)
    }
}

/// Ce que l'utilisateur a en main.
#[derive(Clone, Copy, Debug)]
pub struct Hands {
    /// Un geste est en cours : le tiroir ne suit qu'à la fin.
    pub is_busy: bool,
    /// Une tuile ou un câble est en main, ou le catalogue est ouvert.
    pub carries: bool,
}

/// Une saisie à écrire, et où elle a commencé. Pas de `Debug` : elle ne va dans aucun journal.
#[derive(Clone, PartialEq)]
pub struct Typed {
    pub work: Work,
    pub device: ObjectId,
    pub field: Entry,
    pub text: String,
}

impl Typed {
    /// Les équipements où elle s'écrira.
    fn devices(&self) -> &[ObjectId] {
        let one = || std::slice::from_ref(&self.device);
        self.field.devices().unwrap_or_else(one)
    }
}

/// Le champ qui a le clavier.
struct Active {
    typed: Typed,
    /// La valeur du schéma.
    value: String,
    /// Pourquoi le texte est refusé.
    refusal: Option<String>,
    /// Le texte collé était trop long : il a été coupé.
    is_cut: bool,
    rect: Rect,
    /// Dessiné à cette image.
    is_shown: bool,
}

impl Active {
    fn id(&self) -> Id {
        entry_id(self.typed.work, &self.typed.device, &self.typed.field)
    }

    fn is_intact(&self) -> bool {
        self.typed.text == self.value && self.refusal.is_none()
    }

    /// Vrai si ce qui est tapé change quelque chose. Un champ laissé vide n'efface ni plusieurs objets, ni deux bouts qui diffèrent.
    fn writes(&self) -> bool {
        !self.typed.field.keeps(&self.value, &self.typed.text)
    }

    /// Ce que devient la saisie, de quelque façon qu'on la valide ou qu'on la quitte : tout passe par ici. `is_asked` : par Entrée, le
    /// clavier reste dans le champ.
    fn done(self, is_asked: bool) -> Done {
        // Entrée sur un nom vide : il est refusé, et non remplacé par l'ancien.
        let is_refused = is_asked && self.typed.field.is_needed() && self.typed.text != self.value;
        if is_refused || self.writes() {
            Done::Write(self.typed)
        } else if is_asked && (self.typed.text != self.value || self.typed.field.erases(&self.typed.text)) {
            Done::Waits(self)
        } else {
            Done::Nothing
        }
    }
}

/// Ctrl+A.
fn takes_all(event: &Event) -> bool {
    let Event::Key {
        key,
        physical_key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    let key = input::key(*key, *physical_key, *modifiers);
    let line = key.and_then(|key| shortcuts::find(Chord::new(input::mods(*modifiers), key)));
    line.is_some_and(|line| line.action == Action::SelectAll)
}

/// Ce que devient une saisie.
enum Done {
    /// Elle s'écrit.
    Write(Typed),
    /// Elle ne dit rien : le champ attend toujours.
    Waits(Active),
    /// Il n'y a rien à écrire.
    Nothing,
}

impl Done {
    /// Ce qu'il faut écrire, une fois le champ quitté.
    fn typed(self) -> Option<Typed> {
        match self {
            Self::Write(typed) => Some(typed),
            Self::Waits(_) | Self::Nothing => None,
        }
    }
}

/// Ce qui se passe une fois la saisie écrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// Le clavier reste dans le champ.
    Stay,
    /// Il va au plan.
    Plan,
    /// Il est déjà ailleurs.
    Leave,
}

/// Ce que le tiroir demande.
pub enum Ask {
    /// Le fermer. `by_key` : le cadre du clavier se montre sur le plan.
    Close {
        by_key: bool,
    },
    Do(Action),
    /// Mettre l'équipement au milieu de la vue.
    Center(ObjectId),
    Lock(bool),
    Size(DeviceSize),
    /// Aller à cet autre équipement.
    Go(ObjectId),
    Write(Typed),
    /// Retirer l'adresse de ce port.
    Clear(ObjectId),
    /// Jouer cette commande, qui règle, ajoute ou retire des ports, ou règle un câble.
    Play(Command),
    /// Montrer aussi l'équipement sur cette page.
    Also(crate::also::Page),
    /// Le retirer de toutes les pages.
    Erase,
    /// Ce qui touche à un bout de câble, ou à un agrégat.
    Deed(Deed),
    /// Ouvrir « VLAN du schéma ».
    Vlans,
    /// Ouvrir « Adressage ».
    Addressing,
    /// Donner cette adresse à cet équipement, ou à ce port, si elle se propose encore.
    Give(ObjectId, Option<ObjectId>, Offer),
    /// Noter cette relation, ajoutée depuis l'équipement.
    Relate(Command),
    /// Donner un VLAN à des ports, et ce qu'il faut en dire une fois fait.
    Grant(Command, String),
    /// Ne choisir que cette relation. `by_key` : le clavier va à elle dans le tiroir.
    Choose {
        relation: ObjectId,
        by_key: bool,
    },
    /// Ne choisir que ce câble, de la même façon.
    Cable {
        cable: ObjectId,
        by_key: bool,
    },
    /// Revenir à la revue.
    Review {
        by_key: bool,
    },
}

/// Le champ où va le clavier.
#[derive(Clone, PartialEq)]
enum Enter {
    First,
    Own(Entry),
    /// Le bouton qui donne une adresse à un port.
    Add,
    /// Ce bouton de l'onglet Ports.
    Press(&'static str),
    /// Cet objet d'egui.
    At(Id),
    /// Le premier nom de l'agrégat que l'on crée.
    Union,
}

/// Ce que le tiroir montre.
#[derive(Clone, PartialEq)]
struct Target {
    work: Work,
    devices: Vec<ObjectId>,
    /// Ce qui n'est pas un équipement : des câbles, des relations.
    cables: usize,
    /// Les câbles, s'il n'y a qu'eux.
    links: Vec<ObjectId>,
    /// Les relations, s'il n'y a qu'elles.
    relations: Vec<ObjectId>,
}

impl Target {
    /// L'équipement, le câble ou la relation, s'il est seul.
    fn only(&self) -> Option<&ObjectId> {
        match (&*self.devices, self.cables, self.lines()) {
            ([device], 0, _) => Some(device),
            ([], _, [line]) => Some(line),
            _ => None,
        }
    }

    /// Les câbles seuls, ou les relations seules.
    fn lines(&self) -> &[ObjectId] {
        if self.links.is_empty() {
            &self.relations
        } else {
            &self.links
        }
    }

    /// Ce que règlent ses champs : un câble, ou des équipements sans câble.
    fn written(&self) -> &[ObjectId] {
        match self.only() {
            Some(only) => std::slice::from_ref(only),
            None if self.cables == 0 => &self.devices,
            None => &[],
        }
    }

    /// Ce que le tiroir ne doit pas cacher : l'équipement seul, ou les câbles.
    fn seen(&self) -> &[ObjectId] {
        match self.only() {
            Some(only) => std::slice::from_ref(only),
            None => self.lines(),
        }
    }
}

/// Un appui du bouton gauche sur le plan, avec l'outil Sélection.
struct Press {
    at: Pos2,
    version: Version,
}

/// Le tiroir, d'une image à l'autre. Rien n'en est gardé d'un lancement à l'autre.
#[derive(Default)]
pub struct Properties {
    /// Il se voit, sauf si sa place est prise. Rien de choisi le ferme : seul un clic ou une demande le rouvre, jamais un équipement que l'on
    /// déplace, que l'on pose ou que l'on colle.
    is_open: bool,
    /// On vient de le demander : il s'ouvre même si ce qui est choisi change à cette image.
    is_asked: bool,
    /// Ce que l'on a en main prend sa place : il revient pour ce qu'il montrait, et pour rien d'autre.
    is_covered: bool,
    /// Le schéma regardé, et ceux que l'on a quittés le tiroir ouvert : il y attend.
    work: Option<Work>,
    left: HashSet<Work>,
    /// L'utilisateur l'a fermé : un clic ne le rouvre plus.
    is_refused: bool,
    /// Sa place est prise : il attend, ouvert ou fermé comme il était.
    is_aside: bool,
    tab: Tab,
    target: Option<Target>,
    /// Sa place, quand il se voit.
    room: Option<Room>,
    active: Option<Active>,
    /// Un refus vient d'arriver : son champ et sa raison doivent se voir ensemble.
    explains: bool,
    /// Le dernier champ quitté avait changé.
    had_typed: bool,
    enters: Option<Enter>,
    press: Option<Press>,
    /// Avant cette heure, un second clic en ferait un double : le plan ne bouge pas dessous.
    calm: f64,
    /// Ce que le lecteur d'écran dit de la dernière saisie.
    said: String,
    /// Le schéma dont parle cette phrase, et si elle a déjà été dite tiroir ouvert.
    told: Option<(Work, bool)>,
    /// Un clic l'ouvre une fois ce délai passé.
    waits: bool,
    /// Le plan doit peut-être lui faire place.
    slides: bool,
    /// Un geste a mis là ce qui est choisi : le plan ne bouge pas dessous.
    is_put: bool,
    /// Sa place vient de changer : la fenêtre n'a pas encore déplacé la vue pour sa nouvelle taille.
    is_new: bool,
    /// Le corps repart du haut.
    resets: bool,
    /// Ce qui avait le clavier à la dernière image.
    focused: Option<Id>,
    /// De combien il a défilé.
    offset: f32,
    /// Quand il a commencé à monter du bas.
    opened: Option<f64>,
    heading: head::Heading,
    network: addresses::Network,
    spares: spare::Spares,
    ports: ports::Ports,
    inventory: inventory::Inventory,
    links: cable::Links,
    related: related::Related,
    wired: wires::Wired,
    granted: grant::Granted,
    picture: Option<(String, Drawings)>,
    /// On y est venu d'un point de la revue, pour ce que l'on montre : « Revue » y revient.
    from_review: bool,
    /// Ses boutons, ses onglets et ses champs, à la dernière image.
    own: Vec<Id>,
    /// Le dernier clic dedans : le suivant, au même endroit, ne doit pas toucher autre chose.
    hit: Option<guard::Hit>,
}

impl Properties {
    /// Vrai s'il se voit.
    pub fn is_shown(&self) -> bool {
        self.room.is_some()
    }

    /// Sa place, s'il se voit.
    pub fn room(&self) -> Option<Room> {
        self.room
    }

    /// Vrai si un clic va l'ouvrir dans un instant.
    pub fn is_coming(&self) -> bool {
        self.waits
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        self.own.contains(&id)
    }

    /// Vrai si une saisie n'est pas encore écrite.
    pub fn is_typing(&self) -> bool {
        self.active.as_ref().is_some_and(|active| !active.is_intact())
            || self.ports.is_naming()
            || self.links.is_naming()
            || self.related.is_typing()
            || self.granted.is_typing()
    }

    /// Vrai si le clavier est dans un champ où rien n'est tapé : Ctrl+Z est alors pour le schéma.
    pub fn is_intact(&self, ctx: &Context) -> bool {
        let active = self.active.as_ref().filter(|active| active.is_intact());
        active.is_some_and(|active| ctx.memory(|memory| memory.has_focus(active.id())))
            || self.ports.rests(ctx)
            || self.links.rests(ctx)
            || self.related.rests(ctx)
            || self.granted.rests(ctx)
    }

    /// Vrai si le filtre des ports peut remettre ce que Ctrl+Z vient d'y défaire : Ctrl+Y est alors pour lui.
    pub fn redoes(&self, ctx: &Context) -> bool {
        self.ports.redoes(ctx)
    }

    /// Ctrl+A dans l'onglet Ports choisit ses ports, pas les équipements du plan. Dans un champ, il choisit le texte. À donner avant le plan.
    /// `is_beside` : le dernier clic était dans le tiroir.
    pub fn take_all(&mut self, ctx: &Context, is_beside: bool) {
        let focused = ctx.memory(|memory| memory.focused());
        let zone = self.own.get(self.ports.zone.clone()).unwrap_or_default();
        let is_here = match focused {
            Some(focused) => zone.contains(&focused),
            None => is_beside && !zone.is_empty(),
        };
        if ctx.text_edit_focused() || !is_here {
            return;
        }
        ctx.input_mut(|input| {
            let count = input.events.len();
            input.events.retain(|event| !takes_all(event));
            self.ports.takes_all |= input.events.len() < count;
        });
    }

    /// Vrai si le dernier champ quitté avait changé, que cela se soit écrit ou non.
    pub fn had_typed(&self) -> bool {
        self.had_typed
    }

    /// L'ouvre, à toute taille. `enters` : le clavier va à son premier champ.
    pub fn open(&mut self, enters: bool) {
        (self.is_open, self.is_refused, self.waits) = (true, false, false);
        self.is_asked = true;
        self.enters = enters.then_some(Enter::First);
        // Demandé : aucun second clic n'est attendu.
        self.calm = 0.0;
    }

    /// On y vient d'un point de la revue.
    pub fn comes_from_review(&mut self) {
        self.from_review = true;
    }

    /// Sa place est prise, ou lui est rendue. Prise, aucun clic ne l'ouvre.
    pub fn step_aside(&mut self, is_aside: bool) {
        self.is_aside = is_aside;
        if is_aside {
            (self.waits, self.press) = (false, None);
        }
    }

    /// Le ferme : un clic ne le rouvrira plus. La saisie doit être gardée avant.
    pub fn close(&mut self) {
        (self.is_open, self.is_refused, self.waits) = (false, true, false);
        self.is_asked = false;
        self.left.clear();
        (self.active, self.enters, self.from_review) = (None, None, false);
        (self.ports.form, self.related.form, self.granted.form) = (None, None, None);
        self.heading.is_open = false;
        self.links.close();
    }

    /// Rend la place à la revue. Un clic les rouvrira : on ne les a pas refusées.
    pub fn give_back(&mut self) {
        self.close();
        self.is_refused = false;
    }

    /// Abandonne le nom d'un VLAN que l'on déclare, ou d'un agrégat que l'on crée. Faux si rien n'y est tapé.
    pub fn give_up_form(&mut self) -> bool {
        self.links.give_up()
            || self.give_up_relation()
            || self.give_up_grant()
            || self.ports.form.take_if(|form| form.is_named()).is_some()
    }

    /// Abandonne ce qui est tapé pour les ports choisis. `is_left` : l'appui qui vient d'avoir lieu a quitté un champ. Faux s'il n'y a rien,
    /// ou si l'on a fait autre chose depuis.
    pub fn give_up_shared(&mut self, is_left: bool) -> bool {
        let is_typed = |active: &mut Active| active.typed.field.is_shared() && !active.is_intact();
        let active = self.active.take_if(is_typed);
        let draft = self.ports.draft.take_if(|active| is_left && is_typed(active));
        let voice = self.ports.voice.take_if(|active| is_left && is_typed(active));
        active.is_some() || draft.is_some() || voice.is_some()
    }

    /// Perd ce qui est tapé pour les ports choisis si l'on est passé à autre chose, ou si le schéma ne change plus (`changes`). Rend combien de
    /// ports c'était, et la saisie. Après [`Self::settle`].
    pub fn lose_shared(&mut self, changes: bool) -> Option<(usize, Typed)> {
        let target = self.target.as_ref().filter(|_| changes);
        let is_lost = |active: &mut Active| {
            let Typed {
                work, device, field, ..
            } = &active.typed;
            let is_here =
                target.is_some_and(|own| own.work == *work && own.devices == std::slice::from_ref(device));
            field.is_shared() && !is_here
        };
        let active = self.active.take_if(is_lost);
        let waits = [
            active,
            self.ports.draft.take_if(is_lost),
            self.ports.voice.take_if(is_lost),
        ];
        let typed = waits.into_iter().flatten().next()?.typed;
        self.ports.bulk = None;
        let count = self.ports.checked.len();
        (count > 0 && !typed.field.erases(&typed.text)).then_some((count, typed))
    }

    /// Ce qui est tapé pour les ports choisis attend sous eux : changer le choix ne l'écrit pas. Toute autre saisie est rendue.
    fn set_aside(&mut self, active: Active) -> Option<Active> {
        if active.typed.field.is_shared() {
            self.ports.put_aside(active);
            return None;
        }
        Some(active)
    }

    /// Des VLAN viennent de s'écrire, ou de se déclarer : une déclaration de plus s'y joint tant que le schéma ne change pas. `field` : le
    /// champ d'où ils viennent.
    pub fn wrote(&mut self, version: Version, field: Option<&Entry>) {
        self.ports.since = Some(version);
        let is_bulk = matches!(
            field,
            Some(Entry::PortsAccess(_) | Entry::PortsBoth(..) | Entry::PortsTrunk(_))
        );
        self.ports.is_done |= is_bulk;
        // Déclarer le premier VLAN d'une liste laisse la place au suivant, là où il s'est écrit.
        self.ports.offers = is_bulk || self.ports.offers && matches!(field, Some(Entry::NewVlan(..)));
    }

    /// L'état du schéma juste après les derniers VLAN écrits.
    pub fn since(&self) -> Option<Version> {
        self.ports.since
    }

    /// Un port vient d'arriver : il se déplie, et le clavier va à son nom.
    pub fn welcome(&mut self, port: ObjectId) {
        self.enters = Some(Enter::Own(Entry::PortName(port.clone())));
        self.ports.unfold(port);
    }

    /// Un port vient de partir : le clavier va à la liste.
    pub fn goes_to_list(&mut self) {
        self.enters = Some(Enter::First);
    }

    /// Échap : la saisie revient à l'ancienne valeur, et la rangée vide d'un port s'en va. Dans l'onglet Ports, ce qui est ouvert sous le
    /// clavier se referme, et le filtre se vide. Faux s'il n'y a rien de tout cela.
    pub fn revert(&mut self) -> bool {
        if self.inventory.close() {
            return true;
        }
        if std::mem::take(&mut self.heading.is_open) {
            // Rien n'est tapé : le nom se referme quand même, et le tiroir reste.
            self.active.take_if(|active| active.typed.field == Entry::Title);
            self.enters = Some(Enter::At(head::name_id()));
            return true;
        }
        let is_bare = |active: &mut Active| {
            matches!(active.typed.field, Entry::PortAddress(_))
                && active.value.is_empty()
                && active.is_intact()
        };
        if self.active.take_if(is_bare).is_some() {
            self.enters = Some(Enter::Add);
            return true;
        }
        let Some(active) = self.active.take_if(|active| !active.is_intact()) else {
            if self.fold_union() || self.fold_relation() || self.fold_grant() {
                return true;
            }
            let back = (self.tab == Tab::Ports).then(|| self.ports.escape()).flatten();
            if back.is_some() {
                (self.active, self.enters) = (None, back);
                return true;
            }
            return false;
        };
        self.enters = Some(Enter::Own(active.typed.field));
        true
    }

    /// La saisie est refusée : le champ la garde, et dit pourquoi.
    pub fn refuse(&mut self, mut typed: Typed, value: String, why: String) {
        // Le choix des ports peut encore changer.
        typed.field = typed.field.with_ports(&[]);
        self.explains = true;
        let refused = Active {
            typed,
            value,
            refusal: Some(why),
            is_cut: false,
            rect: Rect::NOTHING,
            is_shown: true,
        };
        let (wrong, other) = refused.parted();
        self.enters = Some(Enter::Own(wrong.typed.field.clone()));
        if let Some(other) = other {
            self.ports.put_aside(other);
        }
        self.active = Some(wrong);
    }

    /// Fait dire au lecteur d'écran ce que la saisie a changé : à l'écran, cela se voit déjà.
    pub fn tell(&mut self, work: Work, said: String) {
        (self.said, self.told) = (said, Some((work, false)));
    }

    /// Oublie la phrase d'un autre schéma, ou d'un tiroir qui s'est fermé depuis. Celle que dit la fermeture elle-même reste.
    fn hush(&mut self, work: Work) {
        let is_shown = self.is_shown();
        let Some((own, is_heard)) = &mut self.told else {
            return;
        };
        if *own != work || *is_heard && !is_shown {
            self.said.clear();
            self.told = None;
        } else {
            *is_heard |= is_shown;
        }
    }

    /// Le clavier reste dans ce champ, son texte choisi. Le champ des ports choisis se referme, et le nom de l'en-tête aussi : c'est fait.
    pub fn stay(&mut self, field: Entry) {
        self.enters = Some(match field {
            Entry::Title => {
                self.heading.is_open = false;
                Enter::At(head::name_id())
            }
            Entry::PortsAccess(_) | Entry::PortsBoth(..) | Entry::PortsTrunk(_) => {
                (self.ports.bulk, self.ports.is_done) = (None, false);
                let is_trunk = matches!(field, Entry::PortsTrunk(_));
                Enter::Press(if is_trunk { TRUNK_FOR } else { ACCESS_FOR })
            }
            field => Enter::Own(field),
        });
    }

    /// Au début d'une image : décide s'il se voit, où, et ce qu'il montre. Rend la saisie à écrire si son champ s'en va.
    pub fn settle(
        &mut self,
        ui: &Ui,
        bars: &Bars,
        (work, session): (Option<Work>, &Session),
        hands: Hands,
    ) -> Option<Typed> {
        let (now, is_pressed) = ui.input(|input| (input.time, input.pointer.any_pressed()));
        let is_asked = std::mem::take(&mut self.is_asked);
        if let Some(work) = work.filter(|work| self.work != Some(*work)) {
            let waited = self.left.remove(&work);
            if let Some(before) = self.work.replace(work) {
                if self.is_open && !is_asked {
                    self.left.insert(before);
                }
                // Ouvert, il suit ce qui était déjà choisi dans l'autre schéma.
                self.is_open |= waited;
            }
        }
        // Un appui commence un autre geste, peut-être un déplacement : il reprend l'attente à son compte.
        if self.waits && !is_pressed {
            if now >= self.calm {
                self.waits = false;
                self.is_open |= !clicked(session).is_empty();
            } else {
                ui.ctx().request_repaint_after_secs((self.calm - now) as f32);
            }
        }
        let is_elsewhere = self
            .target
            .as_ref()
            .is_some_and(|target| Some(target.work) != work);
        if is_elsewhere {
            // Le clic était pour l'autre schéma.
            (self.waits, self.press) = (false, None);
            self.said.clear();
        }
        let covered = self.target.clone().filter(|_| self.is_covered);
        let before = self.target.clone().filter(|_| self.room.is_some());
        if !hands.is_busy || is_elsewhere {
            self.target = work.and_then(|work| target(work, session));
        }
        // Rien à montrer : il se ferme pour de bon. Ce que l'on déplace ou pose ensuite ne le ramène pas.
        let is_idle = !hands.is_busy && !self.is_aside && work.is_some();
        let is_other = covered.is_some() && covered != self.target;
        if is_idle && !is_asked && (self.target.is_none() || is_other) {
            self.is_open = false;
        }
        if is_elsewhere {
            // Le clavier allait à un champ de l'autre schéma.
            self.enters.take_if(|enters| *enters != Enter::First);
        }
        // Des équipements et des câbles ensemble : rien qu'une phrase.
        let is_short = self
            .target
            .as_ref()
            .is_some_and(|target| target.cables > 0 && target.lines().is_empty());
        let room = Room::new(ui, bars, drawer::WIDTH, is_short.then_some(SHORT));
        let has_room = !self.is_aside && (room.opens_alone || !hands.carries);
        let is_shown = self.is_open && self.target.is_some() && has_room;
        self.is_covered = self.is_open && self.target.is_some() && !self.is_aside && !has_room;
        let was = std::mem::replace(&mut self.room, is_shown.then_some(room));
        let is_put = !hands.is_busy && std::mem::take(&mut self.is_put);
        self.is_put |= hands.carries;
        if !is_shown {
            self.opened = None;
            self.own.clear();
        } else if before != self.target || was != self.room {
            // Il se voyait déjà : on vient de mettre là ce qu'il montre.
            (self.slides, self.is_new) = (was.is_none() || !is_put, was != self.room);
            self.resets |= before != self.target;
        }
        // Passer à autre chose oublie d'où l'on venait.
        self.from_review &= is_shown
            && before
                .as_ref()
                .is_none_or(|own| Some(own) == self.target.as_ref());
        if !is_shown || before != self.target {
            // Aller ailleurs abandonne la question : rien n'est encore créé.
            (self.links.form, self.related.form) = (None, None);
            self.heading.is_open = false;
        }
        // Aller aux VLAN du schéma met le tiroir de côté : ce que l'on donnait attend son retour.
        let target = self.target.as_ref().filter(|_| self.is_open);
        let device = target.and_then(|own| Some((own.work, own.only()?)));
        self.granted.follows(device);
        self.ports.follows(device);
        let is_gone = |work: Work, objects: &[ObjectId]| {
            let own = self.target.as_ref().filter(|_| is_shown);
            own.is_none_or(|own| own.work != work || own.written() != objects)
        };
        let active = self.active.as_ref().map(|active| &active.typed);
        let goes = active.is_some_and(|typed| is_gone(typed.work, typed.devices()))
            || self
                .ports
                .naming()
                .is_some_and(|(work, device)| is_gone(*work, std::slice::from_ref(device)));
        if goes { self.leave(ui.ctx(), 0) } else { None }
    }

    /// De combien le plan doit encore glisser pour que l'équipement, son nom et son adresse ne soient pas dessous. `left` : ce qu'il va
    /// déjà faire. `free` : ce que les barres laissent.
    pub fn slides(&mut self, ui: &Ui, session: &Session, left: Vec2, free: Rect) -> Option<Vec2> {
        let room = self.room.filter(|_| self.slides)?;
        if std::mem::take(&mut self.is_new) {
            ui.ctx().request_repaint();
            return None;
        }
        let now = ui.input(|input| input.time);
        if now < self.calm {
            ui.ctx().request_repaint_after_secs((self.calm - now) as f32);
            return None;
        }
        let seen = self.target.as_ref()?.seen();
        if seen.is_empty() {
            self.slides = false;
            return None;
        }
        // Un équipement qui vient d'arriver attend le plan qui le place.
        let whole = surroundings(session, seen, ui.max_rect().min)?.translate(left);
        self.slides = false;
        let by = way_out(whole, room, free);
        (by != Vec2::ZERO).then_some(by)
    }

    /// Un clic sur le plan, à suivre jusqu'à son relâchement. `pressed` : un bouton vient de s'y enfoncer. `holds` : l'outil en main n'est
    /// pas la sélection. `moves` : des équipements bougent, ou un cadre s'ouvre. `before` : l'état du schéma avant les événements.
    pub fn follow(&mut self, ui: &Ui, session: &Session, click: &Click) {
        let delay = ui
            .ctx()
            .options(|options| options.input_options.max_double_click_delay);
        let (is_primary, at, adds, now) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.latest_pos(),
                input.modifiers.command || input.modifiers.shift,
                input.time,
            )
        });
        if click.pressed {
            self.waits = false;
            let counts = is_primary && !adds && !click.holds;
            let origin = ui.input(|input| input.pointer.press_origin()).or(at);
            self.press = origin.filter(|_| counts).map(|at| Press {
                at,
                version: click.before,
            });
        }
        let Some(press) = self.press.take_if(|_| click.moves || !click.is_busy) else {
            return;
        };
        let is_still = at.is_some_and(|at| (at - press.at).length() <= STILL);
        let is_put = click.moves || !is_still || press.version != session.version();
        if is_put || click.holds {
            self.is_put |= is_put;
            return;
        }
        let seen = clicked(session);
        if seen.is_empty() {
            return;
        }
        self.calm = now + delay;
        if self.is_open || self.is_refused {
            return;
        }
        let room = click.room;
        if !room.opens_alone {
            return;
        }
        // Sous le pointeur, il prendrait le second clic d'un double.
        let whole = surroundings(session, &seen, ui.max_rect().min);
        let is_under = room.rect.contains(press.at)
            || whole.is_some_and(|whole| room.rect.expand(AIR).intersects(whole));
        if is_under {
            self.waits = true;
        } else {
            self.is_open = true;
        }
        ui.ctx().request_repaint();
    }

    /// Ferme le champ, avec ce qui est tapé dans les `count` premiers événements de cette image. Rend la saisie à écrire. Celle de plusieurs
    /// ports n'en est pas : elle attend qu'on la valide.
    pub fn leave(&mut self, ctx: &Context, count: usize) -> Option<Typed> {
        let active = self.take(ctx, count);
        let typed = active
            .and_then(|active| self.set_aside(active))
            .and_then(|active| active.done(false).typed());
        typed.or_else(|| {
            let typed = self.ports.named(ctx, count)?;
            self.had_typed = true;
            Some(typed)
        })
    }

    fn take(&mut self, ctx: &Context, count: usize) -> Option<Active> {
        let mut active = self.active.take()?;
        self.inventory.forget_places();
        let id = active.id();
        if count > 0 && ctx.memory(|memory| memory.has_focus(id)) {
            // Le champ reste à l'écran : il ne doit pas les voir une seconde fois.
            let (mut typed, mut rank) = (Vec::new(), 0);
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    rank += 1;
                    let takes = rank <= count && is_typed(event);
                    if takes {
                        typed.push(event.clone());
                    }
                    !takes
                });
            });
            let (most, is_long) = (active.typed.field.most(), active.typed.field.is_long());
            catch_up_in(ctx, (id, is_long), &mut active.typed.text, None, most, &typed);
        }
        self.had_typed = !active.is_intact();
        if self.had_typed {
            // Une autre saisie : la phrase de la précédente n'a plus cours.
            self.said.clear();
        }
        Some(active)
    }

    /// F2, sur le nom de l'en-tête : il s'écrit là. Partout ailleurs, F2 reste au plan.
    fn opens_name(&mut self, ctx: &Context) {
        let is_asked = |event: &Event| matches!(event, Event::Key { key: Key::F2, pressed: true, modifiers, .. } if !modifiers.any());
        let is_opened = ctx.input_mut(|input| {
            let rank = input.events.iter().position(is_asked);
            rank.map(|rank| input.events.remove(rank)).is_some()
        });
        let id = self.target.as_ref().and_then(|own| Some((own.work, own.only()?)));
        if let Some((work, device)) = id.filter(|_| is_opened) {
            // Le champ a le clavier dès maintenant : ce qui est tapé à cette même image est pour lui, pas pour le plan.
            enter_field_in(ctx, entry_id(work, device, &Entry::Title), "", true);
            self.enters = Some(Enter::Own(Entry::Title));
        }
    }

    /// Les touches qui quittent un champ et le clic à côté, avant que le plan ne les voie. Rend ce qui se passe ensuite, avec la saisie à
    /// écrire s'il y en a une.
    pub fn listen(&mut self, ctx: &Context) -> Option<(Option<Typed>, Option<Entry>, Then)> {
        let focused = ctx.memory(|memory| memory.focused())?;
        if focused == head::name_id() && self.room.is_some() {
            self.opens_name(ctx);
        }
        let active = self.active.as_mut();
        let active = active.filter(|active| active.id() == focused);
        let (is_field, rect) = (active.is_some(), active.as_ref().map(|active| active.rect));
        let own = active.map(|active| active.typed.field.clone());
        let is_long = own.as_ref().is_some_and(Entry::is_long);
        // Ce qu'il propose est à lui, et « Vider pour les 3 » aussi : un clic dedans ne le quitte pas.
        let [list, empty] = self.inventory.places();
        if !is_field && !self.holds(focused) {
            return None;
        }
        ctx.input_mut(|input| {
            for event in input.events.iter_mut().filter(|_| is_field) {
                if let Event::Paste(text) = event {
                    // Un texte collé perd ses lignes et ses signes cachés avant d'être coupé.
                    *text = own
                        .as_ref()
                        .map_or_else(|| one_line(text), |own| own.pasted(text));
                }
            }
        });
        let leaves = |event: &Event| match event {
            Event::Key {
                key: Key::Enter,
                pressed: true,
                modifiers,
                ..
            } if modifiers.alt && !modifiers.command => Some(Then::Plan),
            Event::Key {
                key: Key::Enter,
                pressed: true,
                modifiers,
                ..
            } if is_field && !is_long && !modifiers.any() => Some(Then::Stay),
            Event::Key {
                key: Key::Tab,
                pressed: true,
                modifiers,
                ..
            } if is_field && !modifiers.command && !modifiers.alt => Some(Then::Leave),
            Event::PointerButton {
                pos, pressed: true, ..
            } if [rect, list, empty]
                .iter()
                .flatten()
                .all(|rect| !rect.contains(*pos))
                && is_field =>
            {
                Some(Then::Leave)
            }
            _ => None,
        };
        let found = ctx.input(|input| {
            let mut all = input.events.iter().enumerate();
            all.find_map(|(rank, event)| Some((rank, leaves(event)?)))
        });
        let (rank, then) = found?;
        let field = self.active.as_ref().filter(|_| is_field);
        let field = field.map(|active| active.typed.field.clone());
        if then != Then::Leave {
            ctx.input_mut(|input| drop(input.events.remove(rank)));
        }
        let active = if is_field { self.take(ctx, rank) } else { None };
        let typed = if then == Then::Stay {
            let has_other = active
                .as_ref()
                .is_some_and(|active| self.ports.has_other(&active.typed.field));
            let done = |active: Active| match active.done(true) {
                // Vide, mais le champ d'à côté a de quoi écrire.
                Done::Waits(active) if has_other => Done::Write(active.typed),
                done => done,
            };
            match active.map_or(Done::Nothing, done) {
                Done::Write(typed) => Some(self.ports.for_chosen(typed)),
                Done::Nothing => None,
                Done::Waits(active) => {
                    self.active = Some(active);
                    return None;
                }
            }
        } else {
            active
                .and_then(|active| self.set_aside(active))
                .and_then(|active| active.done(false).typed())
        };
        Some((typed, field, then))
    }
}

/// Un clic en cours, et ce que les outils en font.
pub struct Click {
    pub pressed: bool,
    pub holds: bool,
    pub moves: bool,
    pub is_busy: bool,
    pub before: Version,
    pub room: Room,
}

/// Où tiendrait un tiroir : celui des propriétés comme celui de la revue.
pub fn room(ui: &Ui, bars: &Bars) -> Room {
    Room::new(ui, bars, drawer::WIDTH, None)
}

fn is_typed(event: &Event) -> bool {
    matches!(
        event,
        Event::Text(_) | Event::Paste(_) | Event::Key { pressed: true, .. }
    )
}

/// Le nom d'un champ pour egui. Le même en bas et de côté : une frappe survit au passage de l'un à l'autre. Mais pas au passage à un autre
/// équipement ou à un autre schéma, même s'il vient du même modèle : elle s'y écrirait.
fn entry_id(work: Work, device: &ObjectId, field: &Entry) -> Id {
    Id::unique(("Propriétés", work, device, field))
}

fn target(work: Work, session: &Session) -> Option<Target> {
    // Une zone n'a pas de tiroir : tout ce qui s'en règle est dans sa petite barre.
    let all = session.selection().iter().filter(|id| session.area(id).is_none());
    let all: Vec<&ObjectId> = all.collect();
    let is_device = |id: &&ObjectId| session.document().rank(id).is_some();
    let devices: Vec<ObjectId> = all.iter().copied().filter(is_device).cloned().collect();
    let cables = all.len() - devices.len();
    let (links, relations) = if devices.is_empty() {
        (session.only_cables(), session.only_relations())
    } else {
        (Vec::new(), Vec::new())
    };
    (!all.is_empty()).then_some(Target {
        work,
        devices,
        cables,
        links,
        relations,
    })
}

/// Ce qui ouvre le tiroir au clic : un équipement seul, des câbles ou des relations.
fn clicked(session: &Session) -> Vec<ObjectId> {
    let device = session.selected().map(|device| vec![device.id.clone()]);
    let cables = || Some(session.only_cables()).filter(|all| !all.is_empty());
    device.or_else(cables).unwrap_or_else(|| session.only_relations())
}

/// Combien de câbles comptent pour dégager le plan : avec plus, il n'y a pas de place où les voir tous.
const MOST_SEEN: usize = 32;

/// Ce qu'occupent dans la fenêtre un équipement, ou des câbles et ce qu'ils relient.
fn surroundings(session: &Session, ids: &[ObjectId], corner: Pos2) -> Option<Rect> {
    let mut all: Option<Rect> = None;
    for id in ids.iter().take(MOST_SEEN) {
        let own = if session.document().rank(id).is_some() {
            around(session, id, corner)?
        } else if let Some(own) = session.relation(id) {
            // Ses deux équipements, s'ils sont sur cette page : l'arc est entre eux, ou à peine à côté.
            let ends = [&own.a, &own.b].into_iter();
            let ends = ends.filter_map(|device| around(session, device, corner));
            ends.reduce(|all, icon| all.union(icon))?
        } else {
            // Le câble, et l'icône de ce qu'il relie. Il attend d'être dessiné.
            session.ends(id)?;
            let link = session.link(id)?;
            let own = crate::rename::place_on(corner, &session.place(id)?);
            let ends = [&link.a.device, &link.b.device].into_iter();
            let icons = ends.filter_map(|device| session.place(device));
            icons.fold(own, |all, icon| all.union(crate::rename::place_on(corner, &icon)))
        };
        all = Some(all.map_or(own, |all| all.union(own)));
    }
    all
}

/// Ce qu'occupe un équipement dans la fenêtre : son icône, et ce qui s'écrit à côté.
fn around(session: &Session, id: &ObjectId, corner: Pos2) -> Option<Rect> {
    let icon = crate::rename::place_on(corner, &session.place(id)?);
    let text = session.text_place(id);
    Some(text.map_or(icon, |text| icon.union(crate::rename::place_on(corner, &text))))
}

/// De combien bouger ce qu'un tiroir couvre pour le montrer, sans le pousser hors de ce que laissent les barres.
fn way_out(whole: Rect, room: Room, free: Rect) -> Vec2 {
    if !room.rect.expand(AIR).intersects(whole) {
        return Vec2::ZERO;
    }
    if room.is_below {
        let up = room.rect.top() - AIR - whole.bottom();
        vec2(0.0, up.max(free.top() - whole.top()).min(0.0))
    } else {
        let aside = room.rect.left() - AIR - whole.right();
        vec2(aside.max(free.left() - whole.left()).min(0.0), 0.0)
    }
}
