//! L'écran « Revue » (planches 2D et 2J) : les points à vérifier, à la place du tiroir.
//!
//! Il lit, et n'écrit rien lui-même : choisir un point ne change que ce qui est choisi sur le plan, et la vue s'il le faut ; l'ignorer
//! est un pas que joue l'application. Il ne connaît pas [`crate::properties`] : l'application décide qui occupe la place.

mod acts;
mod check;
mod marks;
pub mod panel;
mod travel;

use crate::drawer::Room;
use crate::input;
use crate::theme::Palette;
use check::Checker;
pub use check::Points;
use eframe::egui::{Context, Event, Id, Key, Modifiers, Rect, Ui};
use kyf_app::files::Work;
use kyf_app::model::{Document, ObjectId};
use kyf_app::review::{self as engine, texts};
use kyf_app::session::Session;
use kyf_app::shortcuts::{self, Action, Chord};
use marks::Marks;
pub(crate) use marks::{Board, Hides, on_window};
use panel::List;
use std::sync::Arc;
pub use travel::Travel;

/// Ce que l'écran demande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Le fermer.
    Close {
        /// Au clavier : il revient au bouton qui l'a ouvert.
        by_key: bool,
    },
    /// Choisir le point de ce rang, et montrer ce qu'il met en cause.
    Choose(usize),
    /// Ignorer le point de ce rang.
    Ignore(usize),
    /// Reprendre celui de ce rang, parmi les ignorés.
    Resume(usize),
    /// Aller régler un agrégat de ce point : le premier, ou le second.
    Bundle(usize, usize),
    /// Alt+Entrée : les propriétés de ce qui est choisi prennent sa place.
    Properties,
}

/// Le point où l'on en est. Il se retrouve par son identifiant : son rang change avec les autres.
#[derive(Clone, Debug, Default)]
struct Spot {
    rank: usize,
    id: String,
    /// Faux tant que l'on n'a fait qu'y arriver : ouvrir la revue ne change pas ce qui est choisi sur le plan.
    is_chosen: bool,
}

/// L'écran, d'une image à l'autre. Rien n'en est gardé d'un lancement à l'autre.
#[derive(Default)]
pub struct Review {
    is_open: bool,
    /// Sa place, quand il se voit.
    room: Option<Room>,
    checker: Checker,
    spot: Spot,
    /// Le clavier va à la liste dès qu'elle est là.
    enters: bool,
    /// Le cadre du clavier se montre.
    rings: bool,
    /// Le point où l'on en est doit se voir.
    reveals: bool,
    /// Les points que l'on a annoncés, et ce qu'un lecteur d'écran en dit.
    told: Option<usize>,
    said: String,
    list: List,
    /// Ses numéros sur le plan.
    marks: Marks,
    /// Ses boutons, à la dernière image, puis les deux flèches d'une fenêtre étroite.
    own: Vec<Id>,
    /// Le dernier appui de la souris était sur lui.
    is_pressed: bool,
    /// Un numéro du plan vient d'être cliqué : le clavier lui revient.
    returns: bool,
    arrows: Vec<Id>,
    /// Sa croix.
    cross: Option<Id>,
    /// Le groupe « Ignorés » est déplié.
    unfolds: bool,
    /// Le point que l'on a quitté pour les propriétés : « Revue » y revient.
    left: Option<Spot>,
}

impl Review {
    /// Avec un autre calcul, pour les essais.
    pub fn with(compute: fn(&Arc<Document>) -> engine::Review) -> Self {
        Self {
            checker: Checker::with(compute),
            ..Self::default()
        }
    }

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
        id == panel::list_id() || self.own.contains(&id)
    }

    /// Vrai si ce qu'il montre est bien ce document, ou s'il est fermé. Pour les essais.
    pub fn is_settled(&self, session: &Session) -> bool {
        !self.is_open || self.checker.is_settled(session)
    }

    /// Combien de points a le schéma que l'on regarde, ouverte ou fermée : le nombre de son bouton. `None` : pas encore su.
    /// Voir [`texts::badge`], [`texts::tip`] et [`texts::button`].
    pub fn points(&self) -> Option<Points> {
        self.checker.points()
    }

    /// Combien de calculs ont été lancés. Pour les essais.
    pub fn runs(&self) -> usize {
        self.checker.runs
    }

    /// L'ouvre. Le clavier va à la liste ; `rings` : on est venu au clavier, et son cadre se montre.
    pub fn open(&mut self, rings: bool) {
        self.forget();
        (self.is_open, self.enters, self.rings) = (true, true, rings);
    }

    /// La quitte pour les propriétés : [`Self::reopen`] reviendra au même point.
    pub fn leave(&mut self) {
        self.left = Some(self.spot.clone());
        self.close();
    }

    /// La rouvre au point que l'on avait quitté.
    pub fn reopen(&mut self, rings: bool) {
        self.open(rings);
        if let Some(spot) = self.left.take() {
            (self.spot, self.reveals) = (spot, true);
        }
    }

    /// Le point de ce rang, ou ce point ignoré.
    pub fn finding(&self, rank: usize, is_ignored: bool) -> Option<engine::Finding> {
        let review = self.checker.found()?;
        let all = if is_ignored {
            &review.ignored
        } else {
            &review.findings
        };
        all.get(rank).cloned()
    }

    /// Un point vient d'être ignoré, ou repris : le clavier va à la liste, sur `to` s'il y revient.
    pub fn moved(&mut self, to: Option<&engine::Finding>) {
        (self.enters, self.reveals) = (true, true);
        if let Some(finding) = to {
            self.spot = Spot {
                id: finding.id.clone(),
                ..Spot::default()
            };
        }
    }

    /// Le ferme. Il garde ce qu'il montre jusqu'à l'image suivante, où sa place part : il ne se vide pas avant.
    pub fn close(&mut self) {
        (self.is_open, self.enters) = (false, false);
    }

    /// Un clic ailleurs : le clavier y reste.
    pub fn stay_out(&mut self) {
        self.enters = false;
    }

    fn forget(&mut self) {
        self.spot = Spot::default();
        (self.enters, self.reveals, self.told) = (false, false, None);
        self.said.clear();
        self.unfolds = false;
    }

    /// Au début d'une image : décide s'il se voit et où, et fait avancer le calcul. `carries` : une tuile ou un câble est en main, ou le
    /// catalogue est ouvert ; sans la place des deux, il s'efface.
    pub fn settle(&mut self, ctx: &Context, room: Room, seen: Option<(Work, &Session)>, carries: bool) {
        if !self.is_open {
            self.forget();
        }
        let has_room = room.opens_alone || !carries;
        self.room = (self.is_open && has_room && seen.is_some()).then_some(room);
        if self.room.is_none() {
            self.own.clear();
            self.arrows.clear();
        }
        let Some((work, session)) = seen else { return };
        if self.checker.turn(ctx, work, session, self.is_open) && self.is_open {
            self.arrive();
        }
    }

    /// Un résultat vient d'arriver, ou de partir avec son schéma : retrouve le point où l'on en était.
    fn arrive(&mut self) {
        let Some(review) = self.checker.found() else {
            self.spot = Spot::default();
            if self.checker.has_failed() {
                (self.said, self.told) = (texts::FAILED.to_owned(), None);
            }
            return;
        };
        let all = &review.findings;
        let same = all.iter().position(|finding| finding.id == self.spot.id);
        self.spot = match same {
            Some(rank) => Spot {
                rank,
                ..std::mem::take(&mut self.spot)
            },
            None => at(&review, self.spot.rank.min(all.len().saturating_sub(1)), false),
        };
        if self.told.replace(all.len()) != Some(all.len()) {
            // À l'ouverture, le clavier arrive sur la liste, qui dit déjà combien elle en a.
            let is_first = self.enters && !all.is_empty();
            self.said = if is_first {
                String::new()
            } else {
                texts::said(&review)
            };
        }
    }

    /// Le point de ce rang est choisi. Rend ce qu'il met en cause : ses câbles, puis ses équipements. Ceux qui ne sont plus là n'y sont
    /// pas.
    pub fn choose(&mut self, rank: usize, document: &Document) -> [Vec<ObjectId>; 2] {
        let Some(review) = self.checker.found() else {
            return Default::default();
        };
        let Some(finding) = review.findings.get(rank) else {
            return Default::default();
        };
        self.spot = at(&review, rank, true);
        self.reveals = true;
        let (mut links, mut devices) = (finding.links.clone(), finding.devices.clone());
        links.retain(|id| document.links().iter().any(|link| link.id == *id));
        devices.retain(|id| document.device(id).is_some());
        [links, devices]
    }

    /// Le rang du point choisi.
    fn chosen(&self) -> Option<usize> {
        self.spot.is_chosen.then_some(self.spot.rank)
    }

    /// Les équipements du point choisi, tant qu'elle se voit : leur nom s'écrit toujours.
    pub fn named(&self) -> Vec<ObjectId> {
        let found = self.checker.found().filter(|_| self.room.is_some());
        let finding = found
            .as_ref()
            .zip(self.chosen())
            .and_then(|(review, rank)| review.findings.get(rank));
        let devices = finding.into_iter().flat_map(|finding| &finding.devices);
        devices.take(marks::NAMED).cloned().collect()
    }

    /// Ce qui se touche de ses numéros, sur le plan.
    pub fn places(&self) -> &[Rect] {
        self.marks.places()
    }

    /// Pose ses numéros sur le plan, seulement quand elle se voit. Voir [`Marks::show`].
    pub fn mark(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        free: (Rect, bool, bool),
    ) -> Option<Ask> {
        let Some(review) = self
            .checker
            .found()
            .filter(|_| self.room.is_some() && self.is_open)
        else {
            self.marks.hide();
            return None;
        };
        let chosen = self.chosen();
        let pressed = self
            .marks
            .show(ui, palette, (&review, chosen, &self.named()), session, free);
        pressed.map(Ask::Choose)
    }

    /// Un clic sur le plan ne prend pas le clavier à la liste.
    pub fn hold_keyboard(&mut self) {
        self.returns = true;
    }

    /// Le clavier va à la liste, sauf s'il est déjà à un de ses boutons.
    pub fn take_keyboard(&self, ctx: &Context) {
        let focused = ctx.memory(|memory| memory.focused());
        if !focused.is_some_and(|id| self.holds(id)) {
            ctx.memory_mut(|memory| memory.request_focus(panel::list_id()));
        }
    }

    /// Les touches pour la liste et les flèches, avant que le plan ne les voie. Celles qui changeraient le schéma n'y font rien : Suppr,
    /// Ctrl+D, Ctrl+V, les lettres, et Ctrl+A, qui choisirait tout le plan. Annuler, enregistrer et les raccourcis de la fenêtre passent.
    pub fn listen(&mut self, ctx: &Context) -> Option<Ask> {
        self.room?;
        let focused = ctx
            .memory(|memory| memory.focused())
            .filter(|id| self.holds(*id))?;
        let asks = |event: &Event| match event {
            Event::Key {
                key: Key::Enter,
                pressed: true,
                modifiers,
                ..
            } => modifiers.alt && !modifiers.command,
            _ => false,
        };
        let has = ctx.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| !asks(event));
            input.events.len() < before
        });
        if has {
            return Some(Ask::Properties);
        }
        let (in_list, on_arrow) = (focused == panel::list_id(), self.arrows.contains(&focused));
        // Sans liste, les touches qui changeraient le schéma se retirent aussi.
        let count = self.checker.found().map_or(0, |review| review.findings.len());
        let (rank, last) = (self.spot.rank, count.saturating_sub(1));
        let mut wanted = None;
        let moved = |key: Key| match key {
            _ if count == 0 => None,
            Key::ArrowUp if in_list => Some(rank.saturating_sub(1)),
            Key::ArrowDown if in_list => Some(rank + 1),
            Key::ArrowLeft if on_arrow => Some(rank.saturating_sub(1)),
            Key::ArrowRight if on_arrow => Some(rank + 1),
            Key::Home if in_list => Some(0),
            Key::End if in_list => Some(last),
            Key::Enter | Key::Space if in_list => Some(rank),
            _ => None,
        };
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::Text(_) | Event::Cut | Event::Paste(_) | Event::PasteImage(_) => false,
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } if edits(*key, *physical_key, *modifiers) => false,
                Event::Key {
                    key: Key::Delete | Key::Backspace,
                    ..
                } => false,
                // V relâchée seule passerait pour un collage : voir [`input::Pasting`].
                Event::Key { key: Key::V, .. } => false,
                Event::Key {
                    key,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } => match moved(*key) {
                    Some(to) => {
                        wanted = Some(to.min(last));
                        false
                    }
                    None => true,
                },
                _ => true,
            });
        });
        self.rings |= wanted.is_some();
        wanted.map(Ask::Choose)
    }
}

/// Vrai si ce raccourci changerait le schéma, ou tout ce qui est choisi.
pub(crate) fn edits(key: Key, physical: Option<Key>, modifiers: Modifiers) -> bool {
    let key = input::key(key, physical, modifiers);
    let line = key.and_then(|key| shortcuts::find(Chord::new(input::mods(modifiers), key)));
    // Tout choisir ne change rien, mais Suppr effacerait tout une fois le clavier revenu au plan.
    line.is_some_and(|line| line.action.edits() || line.action == Action::SelectAll)
}

fn at(review: &engine::Review, rank: usize, is_chosen: bool) -> Spot {
    let id = review.findings.get(rank).map(|finding| finding.id.clone());
    Spot {
        rank,
        id: id.unwrap_or_default(),
        is_chosen,
    }
}
