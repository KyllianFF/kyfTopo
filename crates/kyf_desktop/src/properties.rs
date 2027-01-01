//! Le tiroir des propriétés (planches 1A, 1D, 2C et 2G) : quand il s'ouvre, ce qu'il suit, et ce qui s'y tape.
//!
//! Il est de côté, ou en bas d'une fenêtre étroite. Il ne lit que [`kyf_app::details`] et ne change rien lui-même : l'application joue ce
//! qu'il demande. Une saisie est liée à son schéma, à son équipement et à son champ : elle ne s'écrit nulle part ailleurs.

mod addresses;
pub mod panel;
mod pieces;

use crate::bar::{BETWEEN, Bars, EDGE, MEDIUM};
use crate::drawings::Drawings;
use crate::widgets::catch_up;
use eframe::egui::{Context, Event, Id, Key, Pos2, Rect, Ui, Vec2, pos2, vec2};
use kyf_app::details::Field as Entry;
use kyf_app::files::Work;
use kyf_app::model::{DeviceSize, ObjectId, one_line};
use kyf_app::plan::Version;
use kyf_app::session::Session;
use kyf_app::shortcuts::Action;

/// Sa largeur, de côté.
pub const WIDTH: f32 = 340.0;
/// Sa hauteur, au plus, de côté : plus haut, il cacherait un plan pour rien.
const TALLEST: f32 = 860.0;
/// Sa hauteur, en bas : la part de la fenêtre, puis au moins et au plus.
const LOW: (f32, f32, f32) = (0.52, 240.0, 420.0);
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
    Configuration,
}

impl Tab {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Ports,
        Self::Network,
        Self::Inventory,
        Self::Configuration,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::General => "Général",
            Self::Ports => "Ports",
            Self::Network => "Réseau",
            Self::Inventory => "Inventaire",
            Self::Configuration => "Configuration",
        }
    }

    /// Faux pour un onglet d'un lot à venir.
    fn is_ready(self) -> bool {
        matches!(self, Self::General | Self::Network)
    }

    /// Le suivant que l'on peut montrer, ou le précédent. Lui-même s'il n'y en a pas.
    fn beside(self, forward: bool) -> Self {
        let ready = || Self::ALL.into_iter().filter(|tab| tab.is_ready());
        let found = if forward {
            ready().skip_while(|tab| *tab != self).nth(1)
        } else {
            ready().take_while(|tab| *tab != self).last()
        };
        found.unwrap_or(self)
    }
}

/// Où il tient dans cette fenêtre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub rect: Rect,
    /// En bas, sur toute la largeur.
    pub is_below: bool,
    /// Il y a la place du tiroir et de la barre du bas côte à côte : un clic l'ouvre.
    pub opens_alone: bool,
}

impl Room {
    /// `bars` : les barres sans le tiroir, avec leur bandeau.
    fn new(ui: &Ui, bars: &Bars, is_short: bool) -> Self {
        let all = ui.max_rect();
        if all.width() < MEDIUM {
            let (share, least, most) = LOW;
            let whole = (share * all.height()).round().clamp(least, most);
            let height = if is_short { SHORT } else { whole };
            return Self {
                rect: all.with_min_y(all.bottom() - height),
                is_below: true,
                opens_alone: false,
            };
        }
        let gives_way = bars.with_drawer(ui, WIDTH).gives_way();
        // Sans la place d'aller à côté, la barre du bas reste au milieu : il s'arrête au-dessus d'elle.
        let bottom = if gives_way {
            EDGE
        } else {
            bars.bottom() - EDGE + BETWEEN
        };
        let (right, top) = (all.right() - EDGE, all.top() + bars.top() - EDGE + BETWEEN);
        let bottom = (all.bottom() - bottom).min(top + TALLEST);
        Self {
            rect: Rect::from_min_max(pos2(right - WIDTH, top), pos2(right, bottom)),
            is_below: false,
            opens_alone: gives_way,
        }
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

    /// Ce qu'il faut écrire. Un nom vide reprend l'ancien.
    fn done(self) -> Option<Typed> {
        let is_blank = self.typed.field == Entry::Name && one_line(&self.typed.text).is_empty();
        (self.typed.text != self.value && !is_blank).then_some(self.typed)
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
    Lock(bool),
    Size(DeviceSize),
    /// Aller à cet autre équipement.
    Go(ObjectId),
    Write(Typed),
    /// Retirer l'adresse de ce port.
    Clear(ObjectId),
}

/// Le champ où va le clavier.
#[derive(Clone, PartialEq)]
enum Enter {
    First,
    Own(Entry),
    /// Le bouton qui donne une adresse à un port.
    Add,
}

/// Ce que le tiroir montre.
#[derive(Clone, PartialEq)]
struct Target {
    work: Work,
    devices: Vec<ObjectId>,
    cables: usize,
}

/// Un appui du bouton gauche sur le plan, avec l'outil Sélection.
struct Press {
    at: Pos2,
    version: Version,
}

/// Le tiroir, d'une image à l'autre. Rien n'en est gardé d'un lancement à l'autre.
#[derive(Default)]
pub struct Properties {
    /// Il se voit dès que quelque chose est choisi.
    is_open: bool,
    /// L'utilisateur l'a fermé : un clic ne le rouvre plus.
    is_refused: bool,
    tab: Tab,
    target: Option<Target>,
    /// Sa place, quand il se voit.
    room: Option<Room>,
    active: Option<Active>,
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
    /// Sa place vient de changer : la fenêtre n'a pas encore déplacé la vue pour sa nouvelle taille.
    is_new: bool,
    /// Le corps repart du haut.
    resets: bool,
    /// Quand il a commencé à monter du bas.
    opened: Option<f64>,
    network: addresses::Network,
    picture: Option<(String, Drawings)>,
    /// Ses boutons, ses onglets et ses champs, à la dernière image.
    own: Vec<Id>,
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
    }

    /// Vrai si le clavier est dans un champ où rien n'est tapé : Ctrl+Z est alors pour le schéma.
    pub fn is_intact(&self, ctx: &Context) -> bool {
        let active = self.active.as_ref().filter(|active| active.is_intact());
        active.is_some_and(|active| ctx.memory(|memory| memory.has_focus(active.id())))
    }

    /// Vrai si le dernier champ quitté avait changé, que cela se soit écrit ou non.
    pub fn had_typed(&self) -> bool {
        self.had_typed
    }

    /// L'ouvre, à toute taille. `enters` : le clavier va à son premier champ.
    pub fn open(&mut self, enters: bool) {
        (self.is_open, self.is_refused, self.waits) = (true, false, false);
        self.enters = enters.then_some(Enter::First);
        // Demandé : aucun second clic n'est attendu.
        self.calm = 0.0;
    }

    /// Le ferme : un clic ne le rouvrira plus. La saisie doit être gardée avant.
    pub fn close(&mut self) {
        (self.is_open, self.is_refused, self.waits) = (false, true, false);
        (self.active, self.enters) = (None, None);
    }

    /// Échap : la saisie revient à l'ancienne valeur, et la rangée vide d'un port s'en va. Faux si rien n'est tapé.
    pub fn revert(&mut self) -> bool {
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
            return false;
        };
        self.enters = Some(Enter::Own(active.typed.field));
        true
    }

    /// La saisie est refusée : le champ la garde, et dit pourquoi.
    pub fn refuse(&mut self, typed: Typed, value: String, why: String) {
        self.enters = Some(Enter::Own(typed.field.clone()));
        self.active = Some(Active {
            typed,
            value,
            refusal: Some(why),
            is_cut: false,
            rect: Rect::NOTHING,
            is_shown: true,
        });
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

    /// Le clavier reste dans ce champ, son texte choisi.
    pub fn stay(&mut self, field: Entry) {
        self.enters = Some(Enter::Own(field));
    }

    /// Au début d'une image : décide s'il se voit, où, et ce qu'il montre. Rend la saisie à écrire si son champ s'en va.
    pub fn settle(
        &mut self,
        ui: &Ui,
        bars: &Bars,
        (work, session): (Option<Work>, &Session),
        hands: Hands,
    ) -> Option<Typed> {
        let now = ui.input(|input| input.time);
        if self.waits {
            if now >= self.calm {
                self.waits = false;
                self.is_open |= session.selected().is_some();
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
        let before = self.target.clone().filter(|_| self.room.is_some());
        if !hands.is_busy || is_elsewhere {
            self.target = work.and_then(|work| target(work, session));
        }
        if is_elsewhere {
            // Le clavier allait à un champ de l'autre schéma.
            self.enters.take_if(|enters| *enters != Enter::First);
        }
        let is_short = self
            .target
            .as_ref()
            .is_some_and(|target| target.devices.len() + target.cables > 1);
        let room = Room::new(ui, bars, is_short);
        // Étroite, la fenêtre serait à moitié couverte à chaque clic : sans rien de choisi, il se ferme.
        if session.selection().is_empty() && !room.opens_alone && !hands.is_busy && !hands.carries {
            self.is_open = false;
        }
        let is_shown = self.is_open && self.target.is_some() && (room.opens_alone || !hands.carries);
        let was = std::mem::replace(&mut self.room, is_shown.then_some(room));
        if !is_shown {
            self.opened = None;
            self.own.clear();
        } else if before != self.target || was != self.room {
            (self.slides, self.is_new) = (true, was != self.room);
            self.resets |= before != self.target;
        }
        let goes = self.active.as_ref().is_some_and(|active| {
            let own = self.target.as_ref().filter(|_| is_shown);
            own.is_none_or(|own| {
                own.work != active.typed.work || own.devices != [active.typed.device.clone()]
            })
        });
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
        let [only] = self.target.as_ref()?.devices.as_slice() else {
            self.slides = false;
            return None;
        };
        // Un équipement qui vient d'arriver attend le plan qui le place.
        let whole = surroundings(session, only, ui.max_rect().min)?.translate(left);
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
        if click.moves || click.holds || !is_still || press.version != session.version() {
            return;
        }
        let Some(device) = session.selected() else {
            return;
        };
        self.calm = now + delay;
        if self.is_open || self.is_refused {
            return;
        }
        let room = click.room;
        if !room.opens_alone {
            return;
        }
        // Sous le pointeur, il prendrait le second clic d'un double.
        let whole = surroundings(session, &device.id, ui.max_rect().min);
        let is_under = room.rect.contains(press.at)
            || whole.is_some_and(|whole| room.rect.expand(AIR).intersects(whole));
        if is_under {
            self.waits = true;
        } else {
            self.is_open = true;
        }
        ui.ctx().request_repaint();
    }

    /// Ferme le champ, avec ce qui est tapé dans les `count` premiers événements de cette image. Rend la saisie à écrire.
    pub fn leave(&mut self, ctx: &Context, count: usize) -> Option<Typed> {
        self.take(ctx, count)?.done()
    }

    fn take(&mut self, ctx: &Context, count: usize) -> Option<Active> {
        let mut active = self.active.take()?;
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
            let most = active.typed.field.most();
            catch_up(ctx, id, &mut active.typed.text, None, most, &typed);
        }
        self.had_typed = !active.is_intact();
        if self.had_typed {
            // Une autre saisie : la phrase de la précédente n'a plus cours.
            self.said.clear();
        }
        Some(active)
    }

    /// Les touches qui quittent un champ et le clic à côté, avant que le plan ne les voie. Rend ce qui se passe ensuite, avec la saisie à
    /// écrire s'il y en a une.
    pub fn listen(&mut self, ctx: &Context) -> Option<(Option<Typed>, Option<Entry>, Then)> {
        let focused = ctx.memory(|memory| memory.focused())?;
        let active = self.active.as_mut();
        let active = active.filter(|active| active.id() == focused);
        let (is_field, rect) = (active.is_some(), active.as_ref().map(|active| active.rect));
        if !is_field && !self.holds(focused) {
            return None;
        }
        ctx.input_mut(|input| {
            for event in input.events.iter_mut().filter(|_| is_field) {
                if let Event::Paste(text) = event {
                    // Un texte collé perd ses lignes et ses signes cachés avant d'être coupé.
                    *text = one_line(text);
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
            } if is_field && !modifiers.any() => Some(Then::Stay),
            Event::Key {
                key: Key::Tab,
                pressed: true,
                modifiers,
                ..
            } if is_field && !modifiers.command && !modifiers.alt => Some(Then::Leave),
            Event::PointerButton {
                pos, pressed: true, ..
            } if rect.is_some_and(|rect| !rect.contains(*pos)) => Some(Then::Leave),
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
            // Entrée sur un nom vide : il est refusé, et non remplacé par l'ancien.
            let changed = active.filter(|active| active.typed.text != active.value);
            changed.map(|active| active.typed)
        } else {
            active.and_then(Active::done)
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

/// Où il tiendrait pour un équipement.
pub fn room(ui: &Ui, bars: &Bars) -> Room {
    Room::new(ui, bars, false)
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
    let all = session.selection();
    let is_device = |id: &&ObjectId| session.document().rank(id).is_some();
    let devices: Vec<ObjectId> = all.iter().filter(is_device).cloned().collect();
    let cables = all.len() - devices.len();
    // Un câble a déjà sa barre.
    (!devices.is_empty()).then_some(Target {
        work,
        devices,
        cables,
    })
}

/// Ce qu'occupe un équipement dans la fenêtre : son icône, et ce qui s'écrit à côté.
fn surroundings(session: &Session, id: &ObjectId, corner: Pos2) -> Option<Rect> {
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
