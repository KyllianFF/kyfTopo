//! « VLAN du schéma » (planche 2M), à la place du tiroir, comme la revue : l'application décide qui l'occupe.
//!
//! Le nom et les sous-réseaux d'un VLAN s'écrivent en quittant leur champ, comme le reste du tiroir. Une déclaration a deux champs : elle ne s'écrit que par Entrée
//! ou « Déclarer » ; si le panneau s'en va avec un nom tapé, elle se garde quand elle est possible, et se dit perdue sinon.

pub(super) mod panel;

use super::is_typed;
use crate::drawer::Room;
use crate::widgets::catch_up;
use eframe::egui::{Context, Event, Id};
use kyf_app::details::{self, FEW_VLANS, VlanLine};
use kyf_app::files::Work;
use kyf_app::model::{Color, Document, MAX_SHORT_TEXT, VlanId, one_line};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use std::sync::Arc;

/// Les signes d'un numéro, au plus. Plus que quatre : on voit ce que l'on a tapé de trop, et le refus le cite.
const MOST_DIGITS: usize = 20;

/// Ce que le panneau demande.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Le fermer. `by_key` : le clavier revient d'où il est venu.
    Close { by_key: bool },
    /// Écrire ce nom.
    Name {
        work: Work,
        number: VlanId,
        name: String,
    },
    /// Écrire ces sous-réseaux. `stays` : refusés, ils restent dans leur champ.
    Subnets {
        work: Work,
        number: VlanId,
        text: String,
        stays: bool,
    },
    /// Changer la couleur.
    Color(VlanId, Color),
    /// Déclarer celui-ci, avec son nom.
    Declare {
        work: Work,
        number: VlanId,
        name: String,
        color: Color,
    },
    /// Déclarer un VLAN qu'un câble porte : il se déplie, et son nom attend.
    Adopt(VlanId),
    /// Les déclarer tous.
    AdoptAll,
    /// Le suivre sur le plan, et fermer le panneau.
    Follow(VlanId),
    /// Le retirer de la liste.
    Remove(VlanLine),
    /// Ce texte n'a plus où s'écrire.
    Lose(String),
}

/// Où va le clavier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enter {
    /// Le premier arrêt utile.
    First,
    /// Le bouton « Ajouter un VLAN ».
    Add,
    /// Le champ qui cherche.
    Search,
    /// Le numéro du VLAN que l'on déclare.
    Number,
    /// Cette ligne.
    Row(VlanId),
    /// Son nom.
    Name(VlanId),
    /// Ses sous-réseaux.
    Subnets(VlanId),
    /// Le bouton de ce VLAN qu'un câble porte.
    Carried(VlanId),
    /// La croix : rien d'autre ne se touche.
    Close,
}

/// Un champ de la fiche d'un VLAN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Name,
    Subnets,
}

/// Ce qui se tape dans l'un de ces champs.
struct Naming {
    line: Line,
    work: Work,
    number: VlanId,
    text: String,
    /// Ce que dit le schéma.
    value: String,
    had_keyboard: bool,
    /// Pourquoi ce texte est refusé. Il reste, jusqu'à ce qu'on le change.
    why: Option<String>,
    /// Ce qu'il y a à en dire a déjà été amené sous les yeux.
    is_told: bool,
}

impl Naming {
    fn id(&self) -> Id {
        let field = match self.line {
            Line::Name => "Nom d'un VLAN du schéma",
            Line::Subnets => "Sous-réseaux d'un VLAN du schéma",
        };
        Id::unique((field, self.work, self.number))
    }

    fn most(&self) -> usize {
        match self.line {
            Line::Name => MAX_SHORT_TEXT,
            Line::Subnets => details::MOST_SUBNETS,
        }
    }

    fn is_typed(&self) -> bool {
        self.text != self.value
    }

    /// Ce qui se colle dans ce champ, avant qu'il ne le voie : il n'a qu'une ligne, et chaque ligne collée est un sous-réseau.
    fn join_lines(&self, ctx: &Context) {
        if self.line == Line::Subnets && ctx.memory(|memory| memory.has_focus(self.id())) {
            ctx.input_mut(|input| {
                for event in &mut input.events {
                    if let Event::Paste(text) = event {
                        *text = details::pasted_subnets(text);
                    }
                }
            });
        }
    }

    fn enter(&self) -> Enter {
        match self.line {
            Line::Name => Enter::Name(self.number),
            Line::Subnets => Enter::Subnets(self.number),
        }
    }

    /// Rend ce que dit le schéma.
    fn give_up(&mut self) {
        self.text.clone_from(&self.value);
        self.why = None;
    }

    /// Ce qu'il faut écrire en le quittant.
    fn ask(self) -> Option<Ask> {
        self.is_typed().then(|| self.written(false))
    }

    /// `stays` : on l'écrit sans le quitter.
    fn written(&self, stays: bool) -> Ask {
        let (work, number, text) = (self.work, self.number, self.text.clone());
        match self.line {
            Line::Name => Ask::Name {
                work,
                number,
                name: text,
            },
            Line::Subnets => Ask::Subnets {
                work,
                number,
                text,
                stays,
            },
        }
    }
}

/// Le VLAN que l'on déclare.
struct Form {
    work: Work,
    number: String,
    name: String,
    color: usize,
    /// Le numéro se juge : on a quitté son champ, ou demandé à déclarer.
    is_judged: bool,
    had_number: bool,
    /// Ce qu'on lui reproche a déjà été amené sous les yeux.
    is_told: bool,
}

impl Form {
    fn new(work: Work, document: &Document) -> Self {
        Self {
            work,
            number: String::new(),
            name: String::new(),
            color: details::next_color(document),
            is_judged: false,
            had_number: false,
            is_told: false,
        }
    }

    fn ids(&self) -> [Id; 2] {
        ["numéro", "nom"].map(|field| Id::unique(("VLAN à déclarer", self.work, field)))
    }

    fn is_empty(&self) -> bool {
        self.number.trim().is_empty() && one_line(&self.name).is_empty()
    }

    fn ask(&self, document: &Document) -> Result<Ask, String> {
        let number = details::new_number(document, &self.number)?;
        let (color, _) = details::COLORS[self.color % details::COLORS.len()];
        Ok(Ask::Declare {
            work: self.work,
            number,
            name: self.name.clone(),
            color,
        })
    }
}

/// Où est un VLAN : les câbles qui le portent, puis les ports dont il est le VLAN voix.
#[derive(Clone, Default)]
struct Place {
    cables: Option<String>,
    voice: Option<[String; 3]>,
    /// Et ses sous-réseaux.
    subnets: details::SubnetField,
}

/// Le panneau, d'une image à l'autre. Rien n'en est gardé d'un lancement à l'autre.
#[derive(Default)]
pub struct Vlans {
    is_open: bool,
    /// Sa place, quand il se voit.
    room: Option<Room>,
    /// Ce qu'il montre, pour cet état de ce schéma.
    seen: Option<(Work, Version, Arc<details::Vlans>)>,
    /// La ligne dépliée, et où est ce VLAN.
    open: Option<VlanId>,
    place: Option<(VlanId, Version, Place)>,
    /// Où s'arrête le clavier dans la liste, et dans celle des VLAN pas déclarés.
    row: Option<VlanId>,
    carried: Option<VlanId>,
    search: String,
    form: Option<Form>,
    naming: Option<Naming>,
    /// Les sous-réseaux qui se tapent.
    subnets: Option<Naming>,
    enters: Option<Enter>,
    /// Cette ligne doit se voir, avec ce qui est déplié dessous.
    reveals: Option<VlanId>,
    /// La liste repart du haut.
    resets: bool,
    /// Ce que le lecteur d'écran dit de la dernière action.
    said: String,
    /// Le dernier appui de la souris était sur lui.
    is_pressed: bool,
    /// Ses boutons et ses champs, à la dernière image.
    own: Vec<Id>,
}

impl Vlans {
    /// Vrai s'il est ouvert, même si une tuile ou un câble en main prend sa place un instant.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Sa place, s'il se voit.
    pub fn room(&self) -> Option<Room> {
        self.room
    }

    /// Vrai si cet objet d'egui est à lui.
    pub fn holds(&self, id: Id) -> bool {
        self.own.contains(&id)
    }

    fn fields(&self) -> impl Iterator<Item = &Naming> {
        self.naming.iter().chain(&self.subnets)
    }

    /// Celui des deux champs où quelque chose est tapé.
    fn typed(&mut self) -> Option<&mut Naming> {
        let mut all = self.naming.iter_mut().chain(&mut self.subnets);
        all.find(|own| own.is_typed())
    }

    fn slot(&mut self, line: Line) -> &mut Option<Naming> {
        match line {
            Line::Name => &mut self.naming,
            Line::Subnets => &mut self.subnets,
        }
    }

    /// Vrai si une saisie n'est pas encore écrite.
    pub fn is_typing(&self) -> bool {
        self.fields().any(Naming::is_typed) || self.form.as_ref().is_some_and(|form| !form.is_empty())
    }

    /// Vrai si le clavier est dans un champ où rien n'est tapé : Ctrl+Z est alors pour le schéma.
    pub fn is_intact(&self, ctx: &Context) -> bool {
        let has = |id| ctx.memory(|memory| memory.has_focus(id));
        let mut fields = self.fields().filter(|own| !own.is_typed());
        let form = self.form.as_ref().filter(|form| form.is_empty());
        fields.any(|own| has(own.id())) || form.is_some_and(|form| form.ids().into_iter().any(has))
    }

    /// L'ouvre. Le clavier y va : resté au plan, Suppr y retirerait le câble d'où l'on vient.
    pub fn open(&mut self) {
        (self.is_open, self.enters) = (true, Some(Enter::First));
    }

    /// L'ouvre où une plage s'écrit : dans la fiche d'un VLAN. Si le schéma n'en déclare aucun, et que rien n'en porte, c'est la
    /// déclaration qui s'ouvre.
    pub fn open_to_note(&mut self, work: Option<Work>, session: &Session) {
        self.open();
        let document = session.document();
        if let Some(own) = details::first_to_note(document) {
            (self.row, self.open, self.reveals) = (Some(own), Some(own), Some(own));
            self.enters = Some(Enter::Subnets(own));
        } else if let Some(work) = work
            && session.changes()
            && details::vlans(document).carried.is_empty()
        {
            self.form = Some(Form::new(work, document));
            self.enters = Some(Enter::Number);
        }
    }

    /// Le ferme. Ce qui est tapé doit être gardé avant : voir [`Vlans::leave`] et [`Vlans::leave_form`].
    pub fn close(&mut self) {
        (self.is_open, self.enters) = (false, None);
        (self.naming, self.subnets, self.form) = (None, None, None);
    }

    /// Un clic ailleurs : le clavier y reste.
    pub fn stay_out(&mut self) {
        self.enters = None;
    }

    /// Abandonne ce qui est tapé. Faux s'il n'y a rien.
    pub fn give_up(&mut self) -> bool {
        if let Some(own) = self.typed() {
            own.give_up();
            return true;
        }
        self.form.take_if(|form| !form.is_empty()).is_some()
    }

    /// Échap, le clavier étant à cet objet : ce qui est tapé s'en va, sinon ce qui est ouvert se referme. Faux s'il n'y a plus que le
    /// panneau à fermer.
    pub fn revert(&mut self, from: Id) -> bool {
        if let Some(own) = self.typed() {
            own.give_up();
            let enters = own.enter();
            self.enters = Some(enters);
            return true;
        }
        if from == panel::search_id() && !self.search.is_empty() {
            self.search.clear();
            self.enters = Some(Enter::Search);
            return true;
        }
        if self.form.take().is_some() {
            self.enters = Some(Enter::Add);
            return true;
        }
        let Some(open) = self.open.take() else {
            return false;
        };
        (self.naming, self.subnets) = (None, None);
        (self.enters, self.reveals) = (Some(Enter::Row(open)), Some(open));
        true
    }

    /// Quitte la fiche, avec ce qui vient d'arriver du clavier. Rend ce qu'il faut écrire.
    pub fn leave(&mut self, ctx: &Context) -> Vec<Ask> {
        let all = self.naming.take().into_iter().chain(self.subnets.take());
        all.filter_map(|mut own| {
            let (id, most) = (own.id(), own.most());
            own.join_lines(ctx);
            take_typed(ctx, id, &mut own.text, most);
            own.ask()
        })
        .collect()
    }

    /// Ces sous-réseaux sont refusés : leur champ les garde, et dit pourquoi. `value` : ceux du schéma.
    pub fn refuse(&mut self, text: String, value: String, why: String) {
        if let Some(own) = &mut self.subnets {
            (own.text, own.value, own.is_told) = (text, value, false);
            own.why = Some(why.clone());
            self.said = why;
        }
    }

    /// Le schéma s'enregistre, ou se quitte : une déclaration nommée se garde si elle est possible. Sinon, elle reste ouverte ; `closes` :
    /// le panneau s'en va, et ce qui était tapé se dit perdu.
    pub fn leave_form(&mut self, ctx: &Context, document: &Document, closes: bool) -> Option<Ask> {
        let form = self.form.as_mut()?;
        let [number, name] = form.ids();
        take_typed(ctx, number, &mut form.number, MOST_DIGITS);
        take_typed(ctx, name, &mut form.name, MAX_SHORT_TEXT);
        if one_line(&form.name).is_empty() {
            return None;
        }
        let ask = form.ask(document);
        if ask.is_err() && !closes {
            return None;
        }
        let form = self.form.take()?;
        Some(ask.unwrap_or(Ask::Lose(form.name)))
    }

    /// Celui-ci vient d'arriver. `opens` : il se déplie, et son nom attend ; sinon le clavier va au bouton qui en ajoute un autre.
    pub fn welcome(&mut self, number: VlanId, opens: bool) {
        self.form = None;
        (self.row, self.reveals) = (Some(number), Some(number));
        if opens {
            self.open = Some(number);
            self.enters = Some(Enter::Name(number));
        } else {
            self.enters = Some(Enter::Add);
        }
        // Il est sans nom, ou le sien n'est pas celui que l'on cherche.
        self.search.clear();
        self.said = details::declared(number);
    }

    /// Tous viennent d'arriver : le clavier va au premier.
    pub fn welcome_all(&mut self, first: VlanId, said: String) {
        (self.row, self.reveals, self.enters) = (Some(first), Some(first), Some(Enter::Row(first)));
        self.search.clear();
        self.said = said;
    }

    /// Celui-ci vient de partir : le clavier va à son voisin.
    pub fn gone(&mut self, number: VlanId) {
        let list = self.seen.as_ref().map(|(.., seen)| Arc::clone(seen));
        let beside = list.and_then(|list| {
            let all = &list.declared;
            let at = all.iter().position(|line| line.number == number)?;
            let beside = all.get(at + 1).or_else(|| all.get(at.checked_sub(1)?))?;
            Some(beside.number)
        });
        (self.row, self.reveals) = (beside, beside);
        self.enters = Some(beside.map_or(Enter::First, Enter::Row));
        (self.open, self.naming, self.subnets) = (None, None, None);
        self.said.clear();
    }

    /// Au début d'une image : décide s'il se voit et où, et relit le schéma s'il a changé. `carries` : une tuile ou un câble est en main,
    /// ou le catalogue est ouvert ; sans la place des deux, il s'efface. Rend ce qui se tapait là où l'on ne peut plus écrire.
    pub fn settle(
        &mut self,
        ctx: &Context,
        room: Room,
        seen: Option<(Work, &Session)>,
        carries: bool,
    ) -> Vec<Ask> {
        let has_room = room.opens_alone || !carries;
        self.room = (self.is_open && has_room && seen.is_some()).then_some(room);
        if !self.is_open {
            *self = Self {
                own: Vec::new(),
                ..Self::default()
            };
            return Vec::new();
        }
        let Some((work, session)) = seen else {
            self.own.clear();
            return Vec::new();
        };
        let was = self.seen.as_ref().map(|(own, version, _)| (*own, *version));
        if was.is_some_and(|(own, _)| own != work) {
            // Un autre schéma : ses lignes ne sont pas celles-ci.
            let lost = self.lost();
            *self = Self {
                is_open: true,
                room: self.room,
                enters: self.enters.map(|_| Enter::First),
                ..Self::default()
            };
            self.read(work, session);
            return Vec::from_iter(lost);
        }
        if was != Some((work, session.version())) {
            self.read(work, session);
        }
        if self.room.is_none() {
            self.own.clear();
            return self.leave(ctx);
        }
        let has = |number: VlanId| {
            let list = self.seen.as_ref().map(|(.., list)| &list.declared);
            list.is_some_and(|list| list.iter().any(|line| line.number == number))
        };
        if self.open.is_some_and(|open| !has(open)) {
            // Annulé, ou retiré : ce qui se tapait n'a plus où aller.
            self.open = None;
            return Vec::from_iter(self.lost_line().map(Ask::Lose));
        }
        Vec::new()
    }

    /// Le texte qui se tapait dans la fiche.
    fn lost_line(&mut self) -> Option<String> {
        let all = [self.naming.take(), self.subnets.take()];
        let mut all = all.into_iter().flatten().filter(Naming::is_typed);
        all.next().map(|own| own.text)
    }

    fn lost(&mut self) -> Option<Ask> {
        let form = self.form.take().map(|form| one_line(&form.name));
        let text = self.lost_line().or(form);
        text.filter(|text| !text.is_empty()).map(Ask::Lose)
    }

    fn read(&mut self, work: Work, session: &Session) {
        let list = Arc::new(details::vlans(session.document()));
        self.seen = Some((work, session.version(), list));
    }

    /// Les lignes que la recherche montre : celles du schéma, puis celles des câbles.
    fn found<'a>(&self, list: &'a details::Vlans) -> [Vec<&'a VlanLine>; 2] {
        let searches = searches(list);
        [&list.declared, &list.carried].map(|all| {
            let found = all.iter().filter(|line| !searches || line.matches(&self.search));
            found.collect()
        })
    }
}

/// Vrai s'il y en a trop pour les voir tous.
fn searches(list: &details::Vlans) -> bool {
    list.declared.len() + list.carried.len() > FEW_VLANS
}

/// Ajoute à ce texte ce qui vient d'être tapé dans son champ, et que le champ ne verra pas une seconde fois.
fn take_typed(ctx: &Context, id: Id, text: &mut String, most: usize) {
    if !ctx.memory(|memory| memory.has_focus(id)) {
        return;
    }
    let typed = ctx.input_mut(|input| {
        let (typed, others) = std::mem::take(&mut input.events)
            .into_iter()
            .partition::<Vec<_>, _>(is_typed);
        input.events = others;
        typed
    });
    catch_up(ctx, id, text, None, most, &typed);
}
