//! L'outil Relier : un câble en main, d'un équipement à l'autre, et les bouts d'un câble que l'on rebranche.
//!
//! Le document ne change qu'au dernier port choisi, d'un seul pas : renoncer avant ne laisse rien, pas même un port ajouté.

use super::swap::replug;
use crate::focus::Target;
use crate::session::{Refused, SEEN, Session};
use crate::texts::{self, Notice};
use kyf_edit::{Command, Plug, PlugPort, PortMenu, Refusal, Side};
use kyf_model::{Document, End, Link, Medium, ObjectId, PortKind};
use kyf_scene::label::Side as Beside;
use kyf_scene::{Point, Rect};

/// Autour du centre d'une poignée, en pixels d'écran : là, un appui la prend.
const REACH: f64 = 10.0;
/// Entre un équipement et sa poignée, en pixels d'écran.
const AWAY: f64 = 16.0;
/// Au-delà, les bouts des câbles choisis ne se montrent plus : on ne saurait plus lequel on prend.
const MOST_ENDS: usize = 8;

/// Un câble en main.
pub struct Cable {
    /// Son support ; `None` : d'après les ports.
    medium: Option<Medium>,
    /// Son bout déjà branché.
    from: Option<Plugged>,
    /// Le câble dont un bout est détaché, et lequel. L'autre reste branché.
    moves: Option<(ObjectId, Side)>,
    /// L'équipement dont on choisit un port.
    asks: Option<Asked>,
    /// L'équipement où l'on a tiré le câble : ses ports viendront après ceux du premier.
    then: Option<ObjectId>,
    /// L'équipement d'où on le tire, tant que le bouton est tenu.
    pulled: Option<ObjectId>,
    /// Ce qui était choisi avant que son bout ne se détache : y renoncer le rend.
    before: Vec<ObjectId>,
}

struct Plugged {
    plug: Plug,
    /// Le genre de son port.
    kind: Option<PortKind>,
}

/// Un équipement qui montre ses ports.
pub(super) struct Asked {
    device: ObjectId,
    menu: PortMenu,
    /// Le port en évidence : le proposé, ou celui où les flèches sont allées.
    lit: Option<ObjectId>,
}

impl Asked {
    pub(super) fn new(device: &ObjectId, menu: PortMenu) -> Self {
        Self {
            device: device.clone(),
            lit: menu.proposed.clone(),
            menu,
        }
    }

    pub(super) fn asks(&self) -> (&ObjectId, &PortMenu) {
        (&self.device, &self.menu)
    }
}

/// Une poignée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grip {
    /// À droite d'un équipement, ou à gauche si son nom est à droite : un câble en part.
    Device(ObjectId),
    /// Le bout d'un câble : il s'en détache.
    End(ObjectId, Side),
}

/// Où va le câble en main, à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub enum Tip {
    /// Au pointeur.
    At(Point),
    /// À un équipement.
    On(ObjectId),
}

impl Cable {
    pub(super) fn new(medium: Option<Medium>) -> Self {
        Self {
            medium,
            from: None,
            moves: None,
            asks: None,
            then: None,
            pulled: None,
            before: Vec::new(),
        }
    }

    /// Un câble que l'on tire d'un équipement.
    pub(super) fn pulled(from: &ObjectId) -> Self {
        Self {
            pulled: Some(from.clone()),
            ..Self::new(None)
        }
    }

    /// Le bout d'un câble, détaché. `None` si le document n'a pas ce câble.
    pub(super) fn detach(id: &ObjectId, side: Side, session: &Session) -> Option<Self> {
        let link = session.link(id)?;
        Some(Self {
            moves: Some((id.clone(), side)),
            before: session.selection().to_vec(),
            ..Self::new(Some(link.medium))
        })
    }

    /// Son support ; `None` : d'après les ports.
    pub fn medium(&self) -> Option<Medium> {
        self.medium
    }

    /// L'équipement dont on choisit un port, et ce que montre son menu.
    pub fn asks(&self) -> Option<(&ObjectId, &PortMenu)> {
        self.asks.as_ref().map(Asked::asks)
    }

    /// L'équipement d'où on le tire, tant que le bouton est tenu.
    pub(super) fn puller(&self) -> Option<&ObjectId> {
        self.pulled.as_ref()
    }

    /// Le câble dont un bout est détaché.
    pub(super) fn detached(&self) -> Option<&ObjectId> {
        self.moves.as_ref().map(|(link, _)| link)
    }

    /// On y renonce. Un bout détaché revient, et le choix avec lui.
    pub(super) fn give_up(self, session: &mut Session) {
        if self.moves.is_some() {
            session.select_only(self.before);
        }
    }

    /// L'équipement où il est déjà branché.
    fn start<'a>(&'a self, session: &'a Session) -> Option<&'a ObjectId> {
        match &self.moves {
            Some((link, side)) => Some(&end(session.link(link)?, other(*side)).device),
            None => self.from.as_ref().map(|from| &from.plug.device),
        }
    }

    /// L'équipement d'où il part, et le nom du port où il y est branché. Le nom manque si l'on n'en a pas choisi.
    pub(super) fn start_port(&self, session: &Session) -> Option<(ObjectId, Option<String>)> {
        let id = self.start(session)?;
        let device = session.document().device(id)?;
        let named = |port: &ObjectId| {
            let mut ports = device.interfaces.iter();
            ports.find(|own| own.id == *port).map(|own| own.name.clone())
        };
        let name = match (&self.moves, &self.from) {
            (Some((link, side)), _) => {
                let end = end(session.link(link)?, other(*side));
                end.interface.as_ref().and_then(named)
            }
            (None, Some(from)) => match &from.plug.port {
                PlugPort::Existing(port) => named(port),
                // Il s'ajoutera avec le câble, sous ce nom.
                PlugPort::New(_) => Some(kyf_edit::free_name(device)),
                PlugPort::Unnamed => None,
            },
            (None, None) => None,
        };
        Some((id.clone(), name))
    }

    /// L'autre bout, quand un équipement montre ses ports : celui d'où il part, ou celui où on l'a tiré.
    pub(super) fn facing<'a>(&'a self, session: &'a Session) -> Option<&'a ObjectId> {
        self.asks.as_ref()?;
        self.start(session).or(self.then.as_ref())
    }

    /// Les équipements qui ressortent : ses deux bouts, et celui qu'un clic prendrait. `at` : comme pour [`Cable::line`].
    pub(super) fn ends(&self, at: Option<Point>, session: &Session) -> Vec<ObjectId> {
        let asked = self.asks.as_ref().map(|asked| &asked.device);
        let own = [
            self.start(session),
            self.pulled.as_ref(),
            asked,
            self.then.as_ref(),
        ];
        let mut ends: Vec<ObjectId> = own.into_iter().flatten().cloned().collect();
        // Le menu ouvert a le clavier : l'équipement courant du plan n'est alors pas visé.
        let has_target = at.is_some() || asked.is_none();
        ends.extend(self.target(at, session).filter(|_| has_target).cloned());
        ends.sort_unstable();
        ends.dedup();
        ends
    }

    /// L'équipement sous le pointeur ; sans lui, celui qui a le clavier.
    fn target<'a>(&self, at: Option<Point>, session: &'a Session) -> Option<&'a ObjectId> {
        match at {
            Some(at) => session.device_at(at).map(|device| &device.id),
            None => session
                .current()
                .filter(|id| session.document().rank(id).is_some()),
        }
    }

    /// Ce qu'il y a à faire, en une phrase.
    pub(super) fn hint(&self, session: &Session) -> Notice {
        let name = |id: &ObjectId| session.document().device(id).map(|device| &*device.name);
        let start = self.start(session).and_then(name);
        let asked = self.asks.as_ref().and_then(|asked| name(&asked.device));
        texts::cable_held(self.medium, start, self.moves.is_some(), asked)
    }

    /// Ferme le menu des ports. Le câble reste en main.
    pub(super) fn close(&mut self) {
        (self.asks, self.then) = (None, None);
    }

    /// Ouvre les ports d'un équipement.
    pub(super) fn ask(&mut self, device: &ObjectId, session: &Session) -> Result<(), Refused> {
        self.close();
        self.pulled = None;
        if self.start(session) == Some(device) {
            return Err(Refusal::SameDevice.into());
        }
        let document = session.document();
        let menu = match &self.moves {
            Some((link, side)) => kyf_edit::reconnect_ports(document, device, link, *side)?,
            None => {
                let other = self.from.as_ref().and_then(|from| from.kind);
                kyf_edit::ports(document, device, self.medium, other)?
            }
        };
        self.asks = Some(Asked::new(device, menu));
        Ok(())
    }

    /// Dit quel port le menu met en évidence.
    pub(super) fn light(&mut self, port: Option<&ObjectId>) {
        if let Some(asked) = self.asks.as_mut().filter(|asked| asked.lit.as_ref() != port) {
            asked.lit = port.cloned();
        }
    }

    /// Vrai si l'on choisit le port de départ d'un câble neuf : un autre équipement est alors son arrivée.
    pub(super) fn is_starting(&self) -> bool {
        self.asks.is_some() && self.from.is_none() && self.moves.is_none()
    }

    /// Un équipement est visé. Le menu du départ ouvert, c'est l'arrivée : le port en évidence est pris, et elle montre les siens. S'il
    /// ne peut pas l'être, l'arrivée attend que l'on en choisisse un. Rend ce qu'il faut en dire.
    pub(super) fn visit(
        &mut self,
        device: &ObjectId,
        session: &mut Session,
    ) -> Result<Option<Notice>, Refused> {
        let Some(asked) = self.asks.as_ref().filter(|_| self.is_starting()) else {
            return self.ask(device, session).map(|()| None);
        };
        if asked.device == *device {
            return Ok(None);
        }
        let mut ports = asked.menu.ports.iter();
        let lit = ports.find(|port| Some(&port.id) == asked.lit.as_ref() && port.block.is_none());
        let lit = lit.map(|port| port.id.clone());
        let start = session.document().device(&asked.device);
        let first = start.map(|start| texts::port_first(&start.name));
        self.then = Some(device.clone());
        match lit {
            Some(port) => Ok(self.plug(PlugPort::Existing(port), session)?.1),
            None => Ok(first),
        }
    }

    /// Tire le câble d'un équipement à un autre : les ports du premier, puis ceux du second.
    pub(super) fn pull(&mut self, from: &ObjectId, to: &ObjectId, session: &Session) -> Result<(), Refused> {
        self.ask(from, session)?;
        self.then = Some(to.clone());
        Ok(())
    }

    /// Branche le câble sur le port choisi. Vrai une fois ses deux bouts branchés, avec ce qu'il faut en dire.
    pub(super) fn plug(
        &mut self,
        port: PlugPort,
        session: &mut Session,
    ) -> Result<(bool, Option<Notice>), Refused> {
        let Some(asked) = &self.asks else {
            return Ok((false, None));
        };
        let plug = Plug {
            device: asked.device.clone(),
            port,
        };
        if let Some((link, side)) = &self.moves {
            let command = Command::Reconnect {
                link: link.clone(),
                side: *side,
                to: plug,
            };
            let (link, side, arrival) = (link.clone(), *side, asked.device.clone());
            // L'agrégat de ce bout : son rang, qui le distingue d'un autre du même nom, et son nom.
            let bundle = |session: &Session| {
                let own = end(session.link(&link)?, side);
                let (rank, group) = kyf_edit::aggregate_of(session.document(), own)?;
                Some((rank, group.name.clone()))
            };
            let before = bundle(session);
            let (report, vlans) = replug(&command, &link, side, session)?;
            let after = bundle(session);
            let name = |bundle: &Option<(usize, String)>| {
                let changed = bundle.clone().filter(|_| before != after);
                changed.map(|(_, name)| name)
            };
            let (left, joined) = (name(&before), name(&after));
            let notice = texts::reconnected(left.as_deref(), joined.as_deref());
            session.select_only([link]);
            session.move_keyboard(&arrival);
            return Ok((true, report.map(|_| texts::with_vlans(notice, vlans))));
        }
        let Some(from) = &self.from else {
            let kind = match &plug.port {
                PlugPort::New(kind) => Some(*kind),
                PlugPort::Unnamed => None,
                PlugPort::Existing(id) => {
                    let choice = asked.menu.ports.iter().find(|choice| choice.id == *id);
                    // Le document ne le dirait qu'une fois le second port choisi.
                    if let Some((choice, block)) =
                        choice.and_then(|choice| Some((choice, choice.block.clone()?)))
                    {
                        return Err(Refused::Command(Refusal::PortBlocked {
                            side: Side::Source,
                            port: choice.name.clone(),
                            block,
                        }));
                    }
                    choice.map(|choice| choice.kind)
                }
            };
            self.from = Some(Plugged { plug, kind });
            let then = self.then.take();
            self.asks = None;
            if let Some(then) = then {
                self.ask(&then, session)?;
            }
            return Ok((false, None));
        };
        let command = Command::Connect {
            a: from.plug.clone(),
            b: plug,
            medium: self.medium,
        };
        let arrival = asked.device.clone();
        let joined = match &command {
            Command::Connect { a, b, .. } => [a, b].map(|plug| bundle_at(session.document(), plug)),
            _ => [None, None],
        };
        session.play(&command)?;
        // Le câble neuf est choisi ; le clavier va à l'arrivée, d'où part souvent le suivant.
        session.move_keyboard(&arrival);
        Ok((
            true,
            Some(texts::connected(joined.each_ref().map(Option::as_deref))),
        ))
    }

    /// Son trait : l'équipement d'où il part, et où il va. `at` : le pointeur, s'il est sur le plan. Sans lui, il va à
    /// l'équipement qui a le clavier.
    pub(super) fn line(&self, at: Option<Point>, session: &Session) -> Option<(Option<ObjectId>, Tip)> {
        let asked = self.asks.as_ref().map(|asked| &asked.device);
        let start = self.start(session).or(self.pulled.as_ref());
        if let Some(asked) = asked.cloned() {
            // Au premier menu, le câble n'est encore nulle part, sauf s'il a été tiré jusqu'à un autre.
            return match &self.then {
                Some(then) => Some((Some(asked), Tip::On(then.clone()))),
                None => Some((Some(start?.clone()), Tip::On(asked))),
            };
        }
        let under = self.target(at, session).filter(|id| Some(*id) != start);
        let tip = under.cloned().map(Tip::On);
        Some((start.cloned(), tip.or(at.map(Tip::At))?))
    }
}

/// Le nom de l'agrégat où entre un câble branché là.
fn bundle_at(document: &Document, plug: &Plug) -> Option<String> {
    let PlugPort::Existing(port) = &plug.port else {
        return None;
    };
    let end = End {
        device: plug.device.clone(),
        interface: Some(port.clone()),
    };
    kyf_edit::bundle_of(document, &end).map(str::to_owned)
}

pub(super) fn other(side: Side) -> Side {
    match side {
        Side::Source => Side::Destination,
        Side::Destination => Side::Source,
    }
}

pub(super) fn end(link: &Link, side: Side) -> &kyf_model::End {
    match side {
        Side::Source => &link.a,
        Side::Destination => &link.b,
    }
}

/// Les poignées à montrer : celles de ce qui est choisi, et de ce qui est survolé.
#[derive(Default)]
pub struct Grips {
    /// L'objet survolé. Il reste le même jusqu'à ce que le pointeur s'éloigne de ses poignées.
    near: Vec<ObjectId>,
    all: Vec<(Grip, Point)>,
}

impl Grips {
    /// Les poignées, et leur place à l'écran.
    pub fn all(&self) -> &[(Grip, Point)] {
        &self.all
    }

    /// Celle que ce point prend : la plus proche. L'icône d'un équipement passe avant.
    pub fn at(&self, at: Point, session: &Session) -> Option<&Grip> {
        if self.all.is_empty() || session.is_on_icon(at) {
            return None;
        }
        let away = |place: &Point| (place.x - at.x).hypot(place.y - at.y);
        let near = self.all.iter().map(|(grip, place)| (away(place), grip));
        let near = near.filter(|(away, _)| *away <= REACH);
        near.min_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, grip)| grip)
    }

    /// N'en montre plus.
    pub fn hide(&mut self) {
        self.near.clear();
        self.all.clear();
    }

    /// Remet les poignées d'accord avec le survol, le choix et la vue. `at` : le pointeur, s'il est sur le plan.
    /// `is_shown_only` : ce qui est choisi se montre, sans « + » pour en tirer un câble ni ronds pour en détacher un.
    pub fn look(&mut self, at: Option<Point>, session: &Session, is_shown_only: bool) {
        // Un câble qui passe entre l'équipement et sa poignée ne la prend pas ; un autre équipement, si.
        let is_held = at.is_some_and(|at| self.holds(at, session) && !session.is_on_icon(at));
        if !is_held {
            self.near = match session.hovered() {
                // L'étiquette de plusieurs câbles ne dit pas lequel.
                Some(target @ (Target::Device(_) | Target::Cable(_))) => session.objects(target),
                _ => Vec::new(),
            };
        }
        let chosen = session.selection();
        let near = self.near.iter().filter(|id| !chosen.contains(id));
        let mut all = Vec::new();
        if chosen.len() <= MOST_ENDS && !is_shown_only {
            // Un équipement seul : un câble ne part pas de plusieurs.
            let is_alone = chosen.len() == 1;
            for id in chosen {
                grips(id, is_alone, session, &mut all);
            }
        }
        if self.near.len() <= MOST_ENDS {
            for id in near {
                grips(id, true, session, &mut all);
            }
        }
        self.all = all;
    }

    /// Vrai si le pointeur va de ce qui était survolé à l'une de ses poignées.
    fn holds(&self, at: Point, session: &Session) -> bool {
        self.near.iter().any(|id| {
            self.all.iter().any(|(grip, place)| match grip {
                Grip::Device(own) if own == id => {
                    let way = session.place(id).map(|device| {
                        let edge = Point::new(place.x.clamp(device.min.x, device.max.x), place.y);
                        Rect::from_points(edge, *place).expand(REACH)
                    });
                    way.is_some_and(|way| way.contains(at))
                }
                Grip::End(own, _) if own == id => Rect::square(*place, 2.0 * REACH).contains(at),
                Grip::Device(_) | Grip::End(..) => false,
            })
        })
    }
}

/// Les poignées d'un objet. `is_alone` : il peut avoir celle d'un équipement.
fn grips(id: &ObjectId, is_alone: bool, session: &Session, all: &mut Vec<(Grip, Point)>) {
    if session.document().rank(id).is_some() {
        let place = session.place(id).filter(|_| is_alone);
        if let Some(place) = place.filter(|place| place.width() >= SEEN) {
            let x = if session.name_side(id) == Some(Beside::Right) {
                place.min.x - AWAY
            } else {
                place.max.x + AWAY
            };
            let at = Point::new(x, place.center().y);
            all.push((Grip::Device(id.clone()), at));
        }
    } else if let Some([source, destination]) = session.holds(id) {
        all.push((Grip::End(id.clone(), Side::Source), source));
        all.push((Grip::End(id.clone(), Side::Destination), destination));
    }
}
