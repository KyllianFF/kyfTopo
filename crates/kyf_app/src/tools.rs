//! Les outils : ce que font la souris et le clavier sur le plan. Rien ici ne connaît la fenêtre.
//!
//! La fenêtre traduit ses événements en [`Input`], dans leur ordre, puis finit chaque image par un [`Input::Tick`]. Elle fait ce
//! que demande l'[`Effect`] rendu, et rien d'autre.
//!
//! Un geste retient des identifiants et des places de départ : chaque image repart d'elles, jamais de l'image d'avant.

mod area;
mod connect;
mod free;
mod hand;
pub(crate) mod magnet;
mod note;
mod place;
mod relate;
mod select;
mod swap;

pub use area::{ORDINARY, Pattern};
pub use connect::{Cable, Grip, Tip};
pub(crate) use free::Taken;
pub use magnet::{GRID, MAGNET};
pub(crate) use place::seen;
pub use place::{Offer, landing, offer};
pub use relate::Relating;
pub use select::START;

use crate::area_texts;
use crate::clipboard::{self, Clipboard};
use crate::focus::Target;
use crate::relations::{self, Word};
use crate::session::relations::Leading;
use crate::session::{Handle, Insets, Pen, Refused, Session, Way};
use crate::shortcuts::{self, Action, Arrow, Chord, Key, Mods};
use crate::texts::{self, Notice};
use connect::Grips;
use hand::Pan;
use kyf_catalog::DeviceKind;
use kyf_edit::{PlugPort, PortMenu, Refusal, Side};
use kyf_model::{AreaKind, AreaShape, MAX_COORDINATE, Medium, NoteKind, ObjectId};
use kyf_scene::{Point, Rect};
use place::Placing;
use select::Hold;
use swap::Swap;

/// Distance au bord où le plan défile pendant un geste, en pixels d'écran.
const EDGE: f64 = 40.0;
/// Vitesse de ce défilement, tout au bord ou au-delà, en pixels d'écran par seconde.
const EDGE_SPEED: f64 = 720.0;
/// Une image plus longue ne fait pas défiler davantage, en secondes : après un blocage, le plan ne saute pas.
const LONG_FRAME: f64 = 0.1;
/// Un pas de flèche, dans l'unité du plan ; avec Maj, le second.
const STEPS: (f64, f64) = (20.0, 1.0);
/// Ce que glisse le plan quand rien n'est choisi, en pixels d'écran ; avec Maj, le second.
const SLIDES: (f64, f64) = (80.0, 400.0);

/// Les types que posent les touches S et F.
const BY_KEY: (&str, &str) = ("switch", "pare-feu");

/// L'outil en main.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Choisir et déplacer.
    #[default]
    Select,
    /// Déplacer le plan.
    Hand,
}

/// Un bouton de la souris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Le gauche, d'ordinaire.
    Primary,
    /// Le droit.
    Secondary,
    /// Celui de la molette.
    Middle,
}

/// Les boutons tenus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    /// Le gauche, d'ordinaire.
    pub primary: bool,
    /// Le droit.
    pub secondary: bool,
    /// Celui de la molette.
    pub middle: bool,
}

impl Buttons {
    fn holds(self, button: Button) -> bool {
        match button {
            Button::Primary => self.primary,
            Button::Secondary => self.secondary,
            Button::Middle => self.middle,
        }
    }
}

/// Un événement. Les points sont en pixels d'écran, depuis le coin du plan ; ils peuvent en sortir pendant un geste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// Un bouton s'enfonce sur le plan.
    Press {
        /// Où.
        at: Point,
        /// Lequel.
        button: Button,
        /// Avec quelles touches.
        mods: Mods,
    },
    /// Le pointeur bouge.
    Move {
        /// Où il est.
        at: Point,
    },
    /// Le pointeur est au-dessus d'une barre, ou hors de la fenêtre. Un geste le suit encore, mais rien ne s'y pose.
    Leave,
    /// Un second clic du bouton gauche, au même endroit, aussitôt après le premier. À donner après son relâchement.
    DoubleClick {
        /// Où.
        at: Point,
    },
    /// Un bouton se relâche, où que ce soit.
    Release {
        /// Où.
        at: Point,
        /// Lequel.
        button: Button,
        /// Avec quelles touches.
        mods: Mods,
    },
    /// Une touche s'enfonce, ou se répète. Dans un champ, seuls Échap et F12 sont à donner.
    KeyDown {
        /// Laquelle.
        chord: Chord,
        /// Vrai si elle était déjà tenue.
        repeat: bool,
    },
    /// Une touche se relâche. Seules les flèches et Espace comptent, même dans un champ.
    KeyUp(Key),
    /// Fin d'une image, à donner à chacune, après ses autres événements.
    Tick {
        /// Temps passé depuis la précédente.
        seconds: f64,
        /// Les touches tenues : Alt agit sans que la souris bouge.
        mods: Mods,
        /// Les boutons tenus : un relâchement hors de la fenêtre peut ne jamais arriver.
        buttons: Buttons,
    },
    /// La fenêtre n'est plus au premier plan, ou un autre schéma s'ouvre : tout geste est abandonné, toute touche relâchée.
    FocusLost,
}

/// Ce que la fenêtre doit faire ensuite.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Effect {
    /// Rien.
    #[default]
    None,
    /// L'événement a servi à abandonner un geste : Échap s'arrête là.
    Taken,
    /// Montrer ce message.
    Say(Notice),
    /// Ouvrir le menu de ce qui est choisi, à cette place de l'écran.
    Menu {
        /// Où.
        at: Point,
    },
    /// Ouvrir la ligne qui cherche un équipement à poser.
    Insert(Option<Here>),
    /// Ouvrir le nom de cet équipement ou de cette zone, ou le texte de cette note.
    Rename(ObjectId),
    /// Écrire une note neuve à cette place. Rien n'est encore posé.
    Write(Pen),
    /// Aller à cette page, et y choisir ces objets : un renvoi vient d'être suivi.
    Go(Way),
    /// Donner ce texte au presse-papiers, et montrer ce message.
    Copied {
        /// Les noms, un par ligne.
        text: String,
        /// Ce qui se dit.
        notice: Notice,
    },
    /// Faire ce que seule la fenêtre sait faire.
    Window(Action),
    /// Un défaut du programme : rien n'a changé.
    Failed(Refused),
}

/// Où était le pointeur : à l'écran, et le point de la grille le plus proche dans le plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Here {
    /// En pixels d'écran.
    pub screen: Point,
    /// Dans l'unité du plan.
    pub plan: Point,
}

/// La forme du pointeur sur le plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    /// La flèche.
    #[default]
    Arrow,
    /// Une main ouverte.
    Open,
    /// Une main fermée.
    Closed,
    /// Des équipements se déplacent.
    Move,
    /// Un clic branche un câble, ou en prend un bout.
    Plug,
    /// Un clic mène à une autre page.
    Point,
    /// Un cadre se trace.
    Cross,
    /// Un clic écrit sur le plan.
    Text,
    /// Un bord ou un coin d'une zone se tire, dans le sens de cette poignée.
    Size(Handle),
}

/// Ce que fait un bouton tenu.
enum Hand {
    Pan(Pan),
    Select(Hold),
    /// Le bouton droit : le menu s'ouvre quand il se relâche.
    Menu(Point),
    /// Le cadre d'un renvoi, par l'un de ses câbles : s'y relâcher mène à l'autre page.
    Exit(ObjectId),
    /// Le cadre d'un renvoi de relation, par le premier équipement où il mène.
    Lead(ObjectId),
    /// Une relation est en main, et l'appui est sur un équipement. Vrai si c'est lui qui la commence.
    Relate {
        pressed: Point,
        begins: bool,
    },
    /// La tuile en main se pose quand il se relâche.
    Place,
    /// Un câble est en main. Relâché sur place, le bouton vise un équipement ; plus loin, le plan a glissé.
    Aim {
        pressed: Point,
        pan: Option<Pan>,
    },
    /// Une poignée est tenue, là où l'on a appuyé. Vrai dès que le pointeur est allé assez loin : le câble se tire.
    Pull(Point, bool),
    /// Le cadre d'une zone se trace.
    Trace(area::Trace),
    /// L'outil Texte appuie : il écrit là où il se relâche.
    Write,
    /// Un bord ou un coin d'une zone est tenu.
    Size(area::Pull),
    /// L'appui a tout fait.
    Nothing,
}

/// Ce que font les flèches tenues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    /// Elles déplacent ce qui est choisi : un seul pas à annuler, au relâchement.
    Objects,
    /// Elles changent la taille de la zone choisie, ou la largeur de la note : un seul pas aussi.
    Size,
    /// Elles font glisser le plan.
    Plan,
    /// Elles n'ont rien à déplacer.
    Nothing,
}

/// L'outil en main, et le geste en cours. Il y en a un pour toute la fenêtre.
pub struct Tools {
    tool: Tool,
    /// Le bouton qui a commencé, et ce qu'il fait. Les autres sont ignorés jusqu'à ce qu'il se relâche.
    hand: Option<(Button, Hand)>,
    /// La tuile en main. Elle le reste d'un clic à l'autre, jusqu'à ce qu'on la pose ou qu'on y renonce.
    placing: Option<Placing>,
    /// Le câble en main. Il le reste d'un clic à l'autre, jusqu'à ce que ses deux bouts soient branchés.
    cable: Option<Cable>,
    /// L'outil Zone est en main, jusqu'à ce qu'une zone soit tracée.
    traces: bool,
    /// La sorte et la forme qu'il trace : les dernières employées.
    pattern: Pattern,
    /// L'outil Texte est en main, jusqu'à ce que l'on écrive.
    writes: bool,
    /// Ce qu'il pose : la dernière sorte employée.
    note: NoteKind,
    /// Ce qu'il y a à dire de ce que les flèches viennent de déplacer.
    stayed: Option<Notice>,
    /// Le bout de câble dont un équipement montre les ports. Le câble, lui, n'est pas en main.
    swap: Option<Swap>,
    /// La relation en main, et la dernière sorte que l'on a prise.
    relating: Option<Relating>,
    word: Option<&'static Word>,
    grips: Grips,
    /// Ce qui est choisi l'est pour se montrer : voir [`Self::show_only`].
    is_shown_only: bool,
    /// Vrai si le dernier clic a posé une tuile, puis celui d'avant : un clic de trop n'en ouvre pas le nom.
    has_placed: [bool; 2],
    /// Où est le pointeur, s'il est sur le plan, et ce qui était tenu avec lui.
    at: Point,
    is_over: bool,
    mods: Mods,
    /// Les flèches tenues, et ce qu'elles font.
    arrows: Vec<Arrow>,
    run: Option<Run>,
    /// Espace est tenue. Vrai si elle a servi de main : elle ne choisit alors rien.
    space: Option<bool>,
    scrolls: bool,
    /// Rien ne s'aligne seul : le réglage. C'est alors comme si Alt était toujours tenue.
    is_loose: bool,
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            tool: Tool::default(),
            hand: None,
            placing: None,
            cable: None,
            relating: None,
            word: None,
            traces: false,
            pattern: Pattern::default(),
            writes: false,
            note: NoteKind::Text,
            stayed: None,
            swap: None,
            grips: Grips::default(),
            is_shown_only: false,
            has_placed: [false; 2],
            at: Point::default(),
            is_over: false,
            mods: Mods::NONE,
            arrows: Vec::new(),
            run: None,
            space: None,
            scrolls: false,
            is_loose: false,
        }
    }
}

impl Tools {
    /// Aligne seul ce que l'on pose et ce que l'on déplace, ou non : le réglage « Aimantation ».
    pub fn set_snap(&mut self, snaps: bool) {
        self.is_loose = !snaps;
    }

    /// Repart de rien, comme dans une fenêtre neuve. Le réglage reste.
    pub fn reset(&mut self) {
        *self = Self {
            is_loose: self.is_loose,
            word: self.word,
            pattern: self.pattern,
            note: self.note,
            ..Self::default()
        };
    }

    /// L'outil en main.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Vrai pendant un geste de la souris. Rien ne se survole alors.
    pub fn is_busy(&self) -> bool {
        self.hand.is_some()
    }

    /// Vrai pendant que l'on fait glisser le plan.
    pub fn is_panning(&self) -> bool {
        matches!(self.hand, Some((_, Hand::Pan(_))))
    }

    /// Vrai si ce bouton fait glisser le plan, d'où qu'il parte : celui du milieu, ou le premier avec l'outil main ou Espace.
    pub fn pans(&self, button: Button) -> bool {
        button == Button::Middle || button == Button::Primary && self.is_hand()
    }

    /// Vrai si le plan défile tout seul, près du bord : il faut une autre image.
    pub fn scrolls(&self) -> bool {
        self.scrolls
    }

    /// La tuile en main, armée ou glissée.
    pub fn placing(&self) -> Option<&'static DeviceKind> {
        self.placing.as_ref().map(|placing| placing.kind)
    }

    /// Vrai si le pointeur est sur le plan.
    pub fn is_over(&self) -> bool {
        self.is_over
    }

    /// L'équipement qui suit le pointeur, et où il tomberait dans le plan.
    pub fn preview(&self) -> Option<(&'static DeviceKind, Point)> {
        let placing = self.placing.as_ref()?;
        Some((placing.kind, placing.spot()?))
    }

    /// Ce que trace l'outil Zone. `None` s'il n'est pas en main.
    pub fn tracing(&self) -> Option<Pattern> {
        self.traces.then_some(self.pattern)
    }

    /// La sorte et la forme de la dernière zone tracée : celles que propose Z.
    pub fn pattern(&self) -> Pattern {
        self.pattern
    }

    /// La forme des prochaines zones.
    pub fn set_shape(&mut self, shape: AreaShape) {
        self.pattern.shape = shape;
    }

    /// Le cadre que l'on trace, dans l'unité du plan.
    pub fn traced(&self) -> Option<Rect> {
        match &self.hand {
            Some((_, Hand::Trace(trace))) => trace.frame(),
            _ => None,
        }
    }

    /// Ce qui s'écrit près du pointeur pendant que l'on déplace une zone : ce qui la suit.
    pub fn following(&self, session: &Session) -> Option<(Point, String)> {
        let Some((_, Hand::Select(hold))) = &self.hand else {
            return None;
        };
        let text = area_texts::following(session.sheet(), hold.carried())?;
        Some((self.at, text))
    }

    /// Prend l'outil Zone pour cette sorte. C'était déjà elle : le repose. Vrai s'il est en main.
    pub fn take_area(&mut self, kind: AreaKind, session: &mut Session) -> bool {
        let is_same = self.traces && self.pattern.kind == kind || !session.changes();
        self.cancel(session);
        self.disarm(session);
        self.tool = Tool::Select;
        self.pattern.kind = kind;
        self.traces = !is_same;
        self.grips.hide();
        self.traces
    }

    /// Ce qu'écrit l'outil Texte. `None` s'il n'est pas en main.
    pub fn writing(&self) -> Option<NoteKind> {
        self.writes.then_some(self.note)
    }

    /// La dernière sorte employée : celle que propose T.
    pub fn note_kind(&self) -> NoteKind {
        self.note
    }

    /// Prend l'outil Texte pour cette sorte. C'était déjà elle : le repose. Vrai s'il est en main.
    pub fn take_note(&mut self, kind: NoteKind, session: &mut Session) -> bool {
        let is_same = self.writes && self.note == kind || !session.changes();
        self.cancel(session);
        self.disarm(session);
        self.tool = Tool::Select;
        self.note = kind;
        self.writes = !is_same;
        self.grips.hide();
        self.writes
    }

    /// Écrit une note de cette sorte au milieu de ce qui se voit.
    pub fn write_in_sight(&mut self, kind: NoteKind, session: &mut Session) -> Effect {
        self.note = kind;
        match self.settle(session).and_then(|()| session.can_change()) {
            Ok(()) => Effect::Write(note::in_sight(kind, session)),
            Err(refused) => Effect::Failed(refused),
        }
    }

    /// Pose une zone de cette sorte, de taille ordinaire, au milieu de ce qui se voit. Son nom est alors à donner.
    pub fn pose_area(&mut self, kind: AreaKind, session: &mut Session) -> Effect {
        self.pattern.kind = kind;
        let done = self.settle(session);
        let done = done.and_then(|()| area::pose(self.pattern, session));
        named(done)
    }

    /// Entoure d'une zone les équipements choisis. Son nom est alors à donner.
    pub fn surround(&mut self, session: &mut Session) -> Effect {
        let done = self.settle(session);
        let done = done.and_then(|()| area::surround(self.pattern, session));
        named(done)
    }

    /// Le câble en main.
    pub fn cable(&self) -> Option<&Cable> {
        self.cable.as_ref()
    }

    /// Ce qu'il y a à faire du câble en main, en une phrase.
    pub fn cable_hint(&self, session: &Session) -> Option<Notice> {
        self.cable.as_ref().map(|cable| cable.hint(session))
    }

    /// La relation en main.
    pub fn relating(&self) -> Option<&Relating> {
        self.relating.as_ref()
    }

    /// La sorte que reprend la touche : la dernière choisie.
    pub fn word(&self) -> &'static Word {
        self.word.unwrap_or(&relations::WORDS[0])
    }

    /// Retire la relation de la main sans y renoncer : la page change, et son second équipement est peut-être sur l'autre.
    pub fn lay_relation(&mut self) -> Option<Relating> {
        self.relating.take()
    }

    /// La reprend, si l'on n'a rien pris d'autre.
    pub fn lift_relation(&mut self, own: Option<Relating>) {
        if self.is_empty() {
            self.relating = own;
        }
    }

    /// Ce qu'il y a à faire de la relation en main, en une phrase.
    pub fn relation_hint(&self, session: &Session) -> Option<Notice> {
        self.relating.as_ref().map(|own| own.hint(session))
    }

    /// Le trait de la relation en main : l'équipement d'où elle part, et où elle va.
    pub fn relation_line(&self, session: &Session) -> Option<(ObjectId, Tip)> {
        let at = self.is_over.then_some(self.at);
        self.relating.as_ref()?.line(at, session)
    }

    /// Prend cette sorte de relation. Deux équipements choisis, elle se note tout de suite, le premier choisi d'abord, ou le second si
    /// `is_turned`. Un seul, elle en part.
    pub fn take_relation(&mut self, word: &'static Word, is_turned: bool, session: &mut Session) -> Effect {
        self.cancel(session);
        self.word = Some(word);
        if let Err(refused) = session.can_change() {
            return Effect::Failed(refused);
        }
        let chosen = session.selection().to_vec();
        let chosen: Vec<&ObjectId> = chosen.iter().collect();
        let are_devices = chosen.iter().all(|id| session.sheet().rank(id).is_some());
        self.disarm(session);
        self.tool = Tool::Select;
        self.grips.hide();
        match *chosen {
            [a, b] if are_devices => {
                let ends = if is_turned { [b, a] } else { [a, b] };
                match relate::note(word, ends, session) {
                    Ok(notice) => Effect::Say(notice),
                    Err(refused) => Effect::Say(texts::refused(&refused)),
                }
            }
            _ => {
                let from = match *chosen {
                    [from] if are_devices => Some(from.clone()),
                    _ => None,
                };
                session.select(None);
                self.relating = Some(Relating::new(word, from));
                Effect::None
            }
        }
    }

    /// Un équipement est désigné pour la relation en main. Notée, elle n'y est plus ; refusée, elle y reste.
    fn relate(&mut self, device: &ObjectId, session: &mut Session) -> Effect {
        let Some(own) = &mut self.relating else {
            return Effect::None;
        };
        match own.visit(device, session) {
            Ok(None) => Effect::None,
            Ok(Some(notice)) => {
                self.relating = None;
                Effect::Say(notice)
            }
            Err(refused) => Effect::Say(texts::refused(&refused)),
        }
    }

    /// Le trait du câble en main : l'équipement d'où il part, et où il va.
    pub fn cable_line(&self, session: &Session) -> Option<(Option<ObjectId>, Tip)> {
        let at = self.is_over.then_some(self.at);
        self.cable.as_ref()?.line(at, session)
    }

    /// L'équipement d'où part le câble en main, et ce qui s'écrit près de lui : « Départ 1/5 ». `None` tant qu'il n'est branché nulle part.
    pub fn cable_start(&self, session: &Session) -> Option<(ObjectId, String)> {
        let (id, port) = self.cable.as_ref()?.start_port(session)?;
        Some((id, texts::starts_at(port.as_deref())))
    }

    /// L'autre bout du câble, quand un équipement montre ses ports.
    pub fn facing<'a>(&'a self, session: &'a Session) -> Option<&'a ObjectId> {
        match &self.swap {
            Some(swap) => swap.facing(session),
            None => self.cable.as_ref()?.facing(session),
        }
    }

    /// L'équipement qui montre ses ports, et ce que montre son menu : pour le câble en main, ou pour un bout qui en change.
    pub fn asks(&self) -> Option<(&ObjectId, &PortMenu)> {
        let swap = self.swap.as_ref().map(Swap::asks);
        swap.or_else(|| self.cable.as_ref()?.asks())
    }

    /// Le câble dont un bout change de port, et ce bout, tant que le menu est ouvert.
    pub fn swaps(&self) -> Option<(&ObjectId, Side)> {
        self.swap.as_ref().map(Swap::end)
    }

    /// Montre les ports de ce bout d'un câble, pour en changer. Déjà montrés, les cache.
    pub fn swap_port(&mut self, link: &ObjectId, side: Side, session: &mut Session) -> Effect {
        let is_shown = self.swaps() == Some((link, side));
        self.cancel(session);
        self.disarm(session);
        if is_shown {
            return Effect::None;
        }
        if let Err(refused) = session.can_change() {
            return Effect::Failed(refused);
        }
        match Swap::new(link, side, session) {
            Ok(swap) => {
                self.swap = Some(swap);
                self.grips.hide();
                Effect::None
            }
            Err(refused) => Effect::Failed(refused),
        }
    }

    /// Fait ressortir les équipements où va le câble en main, ou celui qui montre ses ports. À appeler à la fin de chaque image. Vrai si cela change.
    pub fn mark(&self, session: &mut Session) -> bool {
        let at = self.is_over.then_some(self.at);
        let ends = self.cable.as_ref().map(|cable| cable.ends(at, session));
        let swap = self.swap.as_ref().map(|swap| vec![swap.asks().0.clone()]);
        let related = self.relating.as_ref().map(|own| own.ends(at, session));
        session.set_plugged(ends.or(swap).or(related))
    }

    /// Prend un câble en main, à la place de ce qui y était. Sans support, il se fera d'après les ports. Plus rien n'est choisi.
    pub fn take_cable(&mut self, medium: Option<Medium>, session: &mut Session) {
        self.cancel(session);
        self.hold_cable(Cable::new(medium), session);
    }

    fn hold_cable(&mut self, cable: Cable, session: &mut Session) {
        self.disarm(session);
        self.tool = Tool::Select;
        // Un câble ne se branche pas sur un câble : le clavier passe à son arrivée.
        let arrival = session.current().and_then(|id| session.link(id));
        if let Some(arrival) = arrival.map(|link| link.b.device.clone()) {
            session.move_keyboard(&arrival);
        }
        session.select(None);
        self.cable = Some(cable);
        self.grips.hide();
    }

    /// Branche le câble sur ce port de l'équipement dont le menu est ouvert. Un refus laisse tout comme avant, menu ouvert.
    pub fn plug(&mut self, port: PlugPort, session: &mut Session) -> Effect {
        let taken = self.taken(&port);
        let refuse = |refused: &Refused| {
            let is_taken = matches!(refused, Refused::Command(Refusal::PortBlocked { .. }));
            Effect::Say(
                taken
                    .filter(|_| is_taken)
                    .unwrap_or_else(|| texts::refused(refused)),
            )
        };
        if let Some(swap) = &self.swap {
            return match swap.plug(port, session) {
                Ok(notice) => {
                    self.swap = None;
                    notice.map_or(Effect::None, Effect::Say)
                }
                Err(refused) => refuse(&refused),
            };
        }
        let Some(cable) = &mut self.cable else {
            return Effect::None;
        };
        match cable.plug(port, session) {
            Ok((is_done, notice)) => {
                if is_done {
                    self.cable = None;
                }
                session.set_apart(self.cable.as_ref().and_then(Cable::detached));
                notice.map_or(Effect::None, Effect::Say)
            }
            Err(refused) => refuse(&refused),
        }
    }

    /// Ce que dit la bulle de ce port, s'il est pris.
    fn taken(&self, port: &PlugPort) -> Option<Notice> {
        let PlugPort::Existing(id) = port else {
            return None;
        };
        let (_, menu) = self.asks()?;
        let port = menu.ports.iter().find(|port| port.id == *id)?;
        texts::port_taken(port)
    }

    /// Ferme le menu des ports. Un câble en main le reste ; un câble branché n'a pas changé.
    pub fn close_ports(&mut self) {
        self.swap = None;
        if let Some(cable) = &mut self.cable {
            cable.close();
        }
    }

    /// Le port que le menu met en évidence : un clic sur un autre équipement le prend.
    pub fn light(&mut self, port: Option<&ObjectId>) {
        if let Some(cable) = &mut self.cable {
            cable.light(port);
        }
    }

    /// Ouvre les ports d'un équipement pour le câble en main, ou lui mène le câble dont on choisissait le départ. Refusé, il y reste.
    fn ask(&mut self, device: &ObjectId, session: &mut Session) -> Effect {
        let Some(cable) = &mut self.cable else {
            return Effect::None;
        };
        match cable.visit(device, session) {
            Ok(notice) => notice.map_or(Effect::None, Effect::Say),
            Err(refused) => Effect::Say(texts::refused(&refused)),
        }
    }

    /// Les poignées à montrer, et leur place à l'écran.
    pub fn grips(&self) -> &[(Grip, Point)] {
        self.grips.all()
    }

    /// La poignée que prendrait un appui là où est le pointeur.
    pub fn grip(&self, session: &Session) -> Option<&Grip> {
        self.grips.at(self.at, session).filter(|_| self.is_over)
    }

    /// Vrai : la revue a choisi pour montrer, pas pour modifier. Il n'a aucune poignée, jusqu'à ce que l'on revienne à lui.
    pub fn show_only(&mut self, is_shown_only: bool) {
        self.is_shown_only = is_shown_only;
    }

    /// Remet les poignées d'accord avec ce qui est survolé et choisi. À appeler à la fin de chaque image.
    pub fn look(&mut self, session: &Session) {
        let is_free = self.hand.is_none() && self.is_empty();
        if is_free && !self.is_hand() && self.run.is_none() && session.changes() {
            let at = self.is_over.then_some(self.at);
            self.grips.look(at, session, self.is_shown_only);
        } else {
            self.grips.hide();
        }
    }

    /// Prend une tuile en main : le prochain clic sur le plan la pose. La même, et elle est reposée. Vrai si elle est en main.
    pub fn arm(&mut self, kind: &'static DeviceKind, session: &mut Session) -> bool {
        let same = self.placing().is_some_and(|held| held.key == kind.key);
        self.disarm(session);
        self.placing = (!same).then(|| Placing::new(kind));
        !same
    }

    /// Prend une tuile que le bouton gauche fait glisser depuis le catalogue : elle se pose où il se relâche.
    pub fn carry(&mut self, kind: &'static DeviceKind, session: &mut Session) {
        self.cancel(session);
        self.disarm(session);
        self.placing = Some(Placing::new(kind));
        self.hand = Some((Button::Primary, Hand::Place));
        self.is_over = false;
    }

    /// Vrai si l'outil Zone ou l'outil Texte est en main.
    fn marks(&self) -> bool {
        self.traces || self.writes
    }

    /// Vrai si rien n'est en main : ni tuile, ni câble, ni relation, ni zone, ni texte, ni port qui change.
    fn is_empty(&self) -> bool {
        let has_line = self.cable.is_some() || self.relating.is_some();
        self.placing.is_none() && !has_line && self.swap.is_none() && !self.marks()
    }

    /// Repose la tuile, le câble, la relation ou l'outil en main, ou ferme le menu qui change un port. Faux s'il n'y avait rien.
    pub fn disarm(&mut self, session: &mut Session) -> bool {
        if matches!(
            self.hand,
            Some((
                _,
                Hand::Place | Hand::Pull(..) | Hand::Relate { .. } | Hand::Trace(_) | Hand::Write
            ))
        ) {
            self.hand = None;
        }
        let had_cable = self.drop_cable(session) || self.swap.take().is_some();
        let had_line = self.relating.take().is_some() || had_cable;
        let had_tool = self.marks();
        (self.traces, self.writes) = (false, false);
        self.placing.take().is_some() || had_line || had_tool
    }

    /// Repose le câble en main. Faux s'il n'y en avait pas.
    fn drop_cable(&mut self, session: &mut Session) -> bool {
        let cable = self.cable.take();
        let had_cable = cable.is_some();
        if let Some(cable) = cable {
            cable.give_up(session);
        }
        had_cable
    }

    /// Pose un équipement à cette place du plan, ou à la plus proche où il ne recouvre rien ; sans place, au milieu de l'écran.
    pub fn pose(&mut self, kind: &DeviceKind, at: Option<Point>, session: &mut Session) -> Effect {
        let done = self.settle(session).and_then(|()| place::pose(kind, at, session));
        match done {
            Ok(notice) => notice.map_or(Effect::None, Effect::Say),
            Err(refused) => Effect::Failed(refused),
        }
    }

    /// La même chose, déjà relié à l'équipement `from`, sur les ports que dit [`offer`].
    pub fn attach(
        &mut self,
        kind: &DeviceKind,
        at: Option<Point>,
        from: &ObjectId,
        session: &mut Session,
    ) -> Effect {
        let done = self.settle(session);
        match done.and_then(|()| place::attach(kind, at, from, session)) {
            Ok(notice) => notice.map_or(Effect::None, Effect::Say),
            Err(refused) => Effect::Failed(refused),
        }
    }

    /// La forme du pointeur.
    pub fn cursor(&self, session: &Session) -> Cursor {
        match &self.hand {
            Some((_, Hand::Pan(_) | Hand::Aim { pan: Some(_), .. })) => Cursor::Closed,
            Some((_, Hand::Select(hold))) if hold.moves() => Cursor::Move,
            Some((_, Hand::Trace(_))) => Cursor::Cross,
            Some((_, Hand::Size(pull))) => Cursor::Size(pull.handle()),
            None if self.is_hand() => Cursor::Open,
            None if self.traces => Cursor::Cross,
            Some((_, Hand::Write)) => Cursor::Text,
            None if self.writes => Cursor::Text,
            Some((_, Hand::Pull(..) | Hand::Aim { .. } | Hand::Relate { .. })) => Cursor::Plug,
            None if self.cable.is_some() || self.relating.is_some() => Cursor::Plug,
            None if self.grips.at(self.at, session).is_some() => Cursor::Plug,
            Some((_, Hand::Exit(_) | Hand::Lead(_))) => Cursor::Point,
            None if self.exit(session).is_some() || self.lead(session).is_some() => Cursor::Point,
            None if self.is_over && self.placing.is_none() => match session.handle_at(self.at) {
                Some(handle) => Cursor::Size(handle),
                None if matches!(session.hovered(), Some(Target::Area(_) | Target::Note(_))) => Cursor::Move,
                None => Cursor::Arrow,
            },
            _ => Cursor::Arrow,
        }
    }

    /// Le renvoi qu'un clic suivrait là où est le pointeur.
    pub fn exit(&self, session: &Session) -> Option<usize> {
        let is_free = self.is_empty() && self.is_over && !self.is_hand();
        session.exit_at(self.at).filter(|_| is_free)
    }

    /// Le renvoi d'une relation qu'un clic suivrait, de même : le premier équipement où il mène.
    pub fn lead<'a>(&self, session: &'a Session) -> Option<&'a ObjectId> {
        let is_free = self.is_empty() && self.is_over && !self.is_hand();
        let own = session.leading_at(self.at).filter(|_| is_free)?;
        own.others.first().map(|(id, _)| id)
    }

    /// Le cadre de sélection, dans l'unité du plan.
    pub fn frame(&self) -> Option<Rect> {
        match &self.hand {
            Some((_, Hand::Select(hold))) => hold.frame(),
            _ => None,
        }
    }

    /// Les alignements trouvés : du centre de l'équipement saisi à celui sur lequel il s'aligne, dans l'unité du plan. Deux au
    /// plus.
    pub fn guides(&self) -> impl Iterator<Item = (Point, Point)> {
        let guides = match &self.hand {
            Some((_, Hand::Select(hold))) => hold.guides(),
            _ => self.placing.as_ref().map_or([None, None], Placing::guides),
        };
        guides.into_iter().flatten()
    }

    /// Une tuile en main passe avant l'outil : seule Espace fait alors glisser le plan.
    fn is_hand(&self) -> bool {
        self.space.is_some() || self.tool == Tool::Hand && self.placing.is_none() && !self.marks()
    }

    /// Prend un événement.
    pub fn handle(&mut self, input: Input, session: &mut Session, clipboard: &mut Clipboard) -> Effect {
        let done = match input {
            Input::Press { at, button, mods } => self.press(at, button, mods, session),
            Input::Move { at } => {
                (self.at, self.is_over) = (at, true);
                self.follow(session)
            }
            Input::Leave => {
                self.is_over = false;
                self.follow(session)
            }
            Input::DoubleClick { at } => Ok(self.open_name(at, session)),
            Input::Release { at, button, mods } => {
                if self.hand.as_ref().is_some_and(|(own, _)| *own == button) {
                    (self.at, self.mods) = (at, mods);
                    self.release(session)
                } else {
                    Ok(Effect::None)
                }
            }
            Input::KeyDown { chord, repeat } => self.key_down(chord, repeat, session, clipboard),
            Input::KeyUp(key) => self.key_up(key, session),
            Input::Tick {
                seconds,
                mods,
                buttons,
            } => {
                self.mods = mods;
                if self.hand.as_ref().is_some_and(|(own, _)| !buttons.holds(*own)) {
                    self.release(session)
                } else {
                    self.scroll(seconds, session);
                    self.follow(session)
                }
            }
            Input::FocusLost => {
                self.space = None;
                self.mods = Mods::NONE;
                Ok(self.cancel(session))
            }
        };
        done.unwrap_or_else(|refused| {
            self.cancel(session);
            Effect::Failed(refused)
        })
    }

    /// Fait une action de la table, pour un bouton ou un menu. Pendant un geste de la souris, seuls Échap et le zoom agissent.
    pub fn act(&mut self, action: Action, session: &mut Session, clipboard: &mut Clipboard) -> Effect {
        let done = self.run(action, Mods::NONE, session, clipboard);
        done.unwrap_or_else(Effect::Failed)
    }

    /// Abandonne tout geste. Rien n'a changé dans le document, et le choix est celui d'avant le cadre. Espace, si elle est tenue,
    /// ne choisira rien. Une tuile armée le reste, sauf si l'on était en train de la poser.
    fn cancel(&mut self, session: &mut Session) -> Effect {
        self.scrolls = false;
        self.space = self.space.map(|_| true);
        self.arrows.clear();
        let run = self.run.take();
        let hand = self.hand.take();
        let is_taken = hand.is_some() || matches!(run, Some(Run::Objects | Run::Size));
        match hand {
            Some((_, Hand::Select(hold))) => hold.cancel(session),
            Some((_, Hand::Place)) => self.placing = None,
            Some((_, Hand::Pull(..))) => _ = self.drop_cable(session),
            _ => {}
        }
        session.cancel_drag();
        session.reshape(None);
        if is_taken { Effect::Taken } else { Effect::None }
    }

    fn press(
        &mut self,
        at: Point,
        button: Button,
        mods: Mods,
        session: &mut Session,
    ) -> Result<Effect, Refused> {
        match &self.hand {
            // Son relâchement s'est perdu : ce qu'il faisait ne doit pas continuer d'ici.
            Some((own, _)) if *own == button => _ = self.cancel(session),
            Some(_) => return Ok(Effect::None),
            None => {}
        }
        self.settle(session)?;
        (self.at, self.mods, self.is_over) = (at, mods, true);
        let hand = match button {
            Button::Middle => Hand::Pan(Pan::new(at)),
            Button::Primary if self.is_hand() => {
                self.space = self.space.map(|_| true);
                Hand::Pan(Pan::new(at))
            }
            // Un clic ailleurs ferme le menu, et rien d'autre : le plan revient sous le pointeur, qui viserait un autre objet.
            _ if self.swap.take().is_some() => Hand::Nothing,
            Button::Primary if self.placing.is_some() => Hand::Place,
            Button::Primary if self.traces => Hand::Trace(area::Trace::new(at, self.is_free(), session)),
            Button::Primary if self.writes => Hand::Write,
            // Le bouton droit ne vise rien tant que l'outil Zone ou Texte est en main.
            Button::Secondary if self.marks() => Hand::Nothing,
            Button::Primary if self.cable.is_some() => {
                // Ailleurs, le menu ouvert ne sert plus. Sur un équipement, celui du départ dira d'où part le câble.
                let is_starting = self.cable.as_ref().is_some_and(Cable::is_starting);
                if !is_starting || session.device_at(at).is_none() {
                    self.close_ports();
                }
                Hand::Aim {
                    pressed: at,
                    pan: None,
                }
            }
            Button::Primary if self.relating.is_some() => self.aim(at, session),
            Button::Primary if !mods.adds() && self.grips.at(at, session).is_some() => self.grab(at, session),
            Button::Primary if !mods.adds() && session.leading_at(at).is_some() => {
                let own = session.leading_at(at).and_then(|own| own.others.first());
                own.map_or(Hand::Nothing, |(id, _)| Hand::Lead(id.clone()))
            }
            Button::Primary if !mods.adds() && session.exit_at(at).is_some() => {
                let exit = session.exit_at(at).map(Target::Exit);
                let links = exit.map(|exit| session.objects(exit)).unwrap_or_default();
                links.into_iter().next().map_or(Hand::Nothing, Hand::Exit)
            }
            Button::Primary if !mods.adds() && session.handle_at(at).is_some() => {
                area::Pull::new(at, session).map_or(Hand::Nothing, Hand::Size)
            }
            Button::Primary => select::press(at, mods, session).map_or(Hand::Nothing, Hand::Select),
            Button::Secondary if self.cable.is_some() || self.relating.is_some() => Hand::Nothing,
            Button::Secondary => {
                if select::pick(at, session) {
                    Hand::Menu(at)
                } else {
                    Hand::Nothing
                }
            }
        };
        self.hand = Some((button, hand));
        self.follow(session)
    }

    /// Un appui, une relation en main : le premier équipement se prend tout de suite, pour pouvoir glisser jusqu'au second.
    fn aim(&mut self, at: Point, session: &mut Session) -> Hand {
        let under = session.device_at(at).map(|device| device.id.clone());
        let begins = self
            .relating
            .as_ref()
            .is_some_and(|own| own.start(session).is_none());
        let Some(under) = under else {
            return Hand::Aim {
                pressed: at,
                pan: None,
            };
        };
        if begins {
            self.relate(&under, session);
        }
        Hand::Relate { pressed: at, begins }
    }

    /// Prend la poignée qui est là : un câble neuf part de l'équipement, ou le bout d'un câble se détache.
    fn grab(&mut self, at: Point, session: &mut Session) -> Hand {
        let cable = match self.grips.at(at, session) {
            Some(Grip::Device(id)) => Some(Cable::pulled(id)),
            Some(Grip::End(id, side)) => Cable::detach(id, *side, session),
            None => None,
        };
        let Some(cable) = cable else {
            return Hand::Nothing;
        };
        self.hold_cable(cable, session);
        Hand::Pull(at, false)
    }

    /// La poignée se relâche. Sans avoir bougé, le câble reste en main, et l'équipement d'où il part montre ses ports. Tiré jusqu'à un
    /// équipement, il s'y branche ; dans le vide, il est reposé.
    fn let_grip(&mut self, has_moved: bool, session: &mut Session) -> Effect {
        let from = self.cable.as_ref().and_then(Cable::puller).cloned();
        let to = session.device_at(self.at).filter(|_| self.is_over);
        let to = to.map(|device| device.id.clone());
        match (from, to) {
            (Some(from), _) if !has_moved => self.ask(&from, session),
            (None, _) if !has_moved => Effect::None,
            (Some(from), Some(to)) if from != to => {
                let asked = self.cable.as_mut().map(|cable| cable.pull(&from, &to, session));
                match asked {
                    Some(Err(refused)) => Effect::Say(texts::refused(&refused)),
                    _ => Effect::None,
                }
            }
            (None, Some(to)) => self.ask(&to, session),
            _ => {
                self.drop_cable(session);
                Effect::None
            }
        }
    }

    /// Vrai si rien ne s'aligne : Alt est tenue, ou le réglage l'a dit.
    fn is_free(&self) -> bool {
        self.mods.alt || self.is_loose
    }

    fn follow(&mut self, session: &mut Session) -> Result<Effect, Refused> {
        let (is_alone, is_free) = (self.mods.alt, self.is_free());
        session.set_apart(self.cable.as_ref().and_then(Cable::detached));
        let at = self.at;
        let mods = Mods {
            alt: is_free,
            ..self.mods
        };
        let is_far = |from: &Point| (at.x - from.x).hypot(at.y - from.y) > START;
        match &mut self.hand {
            Some((_, Hand::Aim { pressed, pan })) => {
                if pan.is_none() && is_far(pressed) {
                    *pan = Some(Pan::new(*pressed));
                }
                if let Some(pan) = pan {
                    pan.follow(at, session);
                }
            }
            Some((_, Hand::Pull(pressed, has_moved))) => *has_moved |= is_far(pressed),
            Some((_, Hand::Pan(pan))) => pan.follow(self.at, session),
            Some((_, Hand::Select(hold))) => hold.follow(self.at, (mods, is_alone), session)?,
            Some((_, Hand::Trace(trace))) => trace.follow(at, is_free, session),
            Some((_, Hand::Size(pull))) => pull.follow(at, is_free, session),
            Some((
                _,
                Hand::Menu(_)
                | Hand::Exit(_)
                | Hand::Lead(_)
                | Hand::Relate { .. }
                | Hand::Place
                | Hand::Write
                | Hand::Nothing,
            ))
            | None => {}
        }
        if let Some(placing) = &mut self.placing {
            placing.follow(self.is_over.then_some(self.at), mods, session);
        }
        Ok(Effect::None)
    }

    fn release(&mut self, session: &mut Session) -> Result<Effect, Refused> {
        self.follow(session)?;
        self.scrolls = false;
        self.has_placed = [false, self.has_placed[0]];
        match self.hand.take() {
            Some((_, Hand::Select(hold))) => {
                let notice = hold.release(session)?;
                return Ok(notice.map_or(Effect::None, Effect::Say));
            }
            Some((_, Hand::Trace(trace))) => {
                // L'outil Sélection revient : la zone est à nommer. Un clic de trop n'en rouvre pas le nom.
                self.traces = false;
                self.has_placed[0] = true;
                return Ok(named(trace.release(self.pattern, session)));
            }
            Some((_, Hand::Write)) => {
                if self.is_over {
                    self.writes = false;
                    self.has_placed[0] = true;
                    return Ok(Effect::Write(note::at(
                        self.note,
                        self.at,
                        self.is_free(),
                        session,
                    )));
                }
            }
            Some((_, Hand::Size(pull))) => pull.release(session)?,
            Some((_, Hand::Menu(at))) => return Ok(Effect::Menu { at }),
            Some((_, Hand::Exit(link))) => {
                let under = session.exit_at(self.at).filter(|_| self.is_over);
                let is_same = under.is_some_and(|exit| session.objects(Target::Exit(exit)).contains(&link));
                if let Some(way) = session.way(&link).filter(|_| is_same) {
                    // Un clic de trop n'ouvre pas le nom de ce qui arrive sous le pointeur.
                    self.has_placed[0] = true;
                    return Ok(Effect::Go(way));
                }
            }
            Some((_, Hand::Lead(id))) => {
                let under = session.leading_at(self.at).filter(|_| self.is_over);
                let under = under.filter(|own| own.others.iter().any(|(other, _)| *other == id));
                if let Some(way) = under.and_then(Leading::way) {
                    self.has_placed[0] = true;
                    return Ok(Effect::Go(way));
                }
            }
            Some((_, Hand::Relate { pressed, begins })) => {
                let away = (self.at.x - pressed.x).hypot(self.at.y - pressed.y);
                let device = session.device_at(self.at).filter(|_| self.is_over);
                let device = device.map(|device| device.id.clone());
                // Un clic sur le premier l'a seulement désigné : il faut en tirer, ou cliquer le second.
                let device = device.filter(|_| !begins || away > START);
                let own = self.relating.as_ref().and_then(|own| own.start(session));
                let is_back = begins && own == device.as_ref();
                if let Some(device) = device.filter(|_| !is_back) {
                    // Un clic de trop n'ouvre pas le nom du second.
                    self.has_placed[0] = true;
                    return Ok(self.relate(&device, session));
                }
            }
            Some((_, Hand::Place)) => {
                if let Some(placing) = self.placing.take() {
                    self.has_placed[0] |= placing.pose(session)?;
                }
            }
            Some((_, Hand::Aim { pan: None, .. })) => {
                let device = session.device_at(self.at).map(|device| device.id.clone());
                return Ok(device.map_or(Effect::None, |device| self.ask(&device, session)));
            }
            Some((_, Hand::Pull(_, has_moved))) => return Ok(self.let_grip(has_moved, session)),
            Some((_, Hand::Pan(_) | Hand::Aim { .. } | Hand::Nothing)) | None => {}
        }
        Ok(Effect::None)
    }

    /// Un double clic sur un équipement ou une zone ouvre son nom ; sur une note, son texte.
    fn open_name(&self, at: Point, session: &Session) -> Effect {
        if self.hand.is_some() || !self.is_empty() || self.has_placed[1] || self.is_hand() || self.mods.adds()
        {
            return Effect::None;
        }
        let objects = session.target_at(at).map(|target| session.objects(target));
        let mut named = objects.into_iter().flatten().filter(|id| {
            let is_area = session.area(id).is_some() || session.note(id).is_some();
            session.document().rank(id).is_some() || is_area
        });
        match named.next_back() {
            None => Effect::None,
            Some(id) => session
                .can_change()
                .map_or_else(Effect::Failed, |()| Effect::Rename(id)),
        }
    }

    /// Où est le pointeur, s'il est sur le plan.
    fn here(&self, session: &Session) -> Option<Here> {
        self.is_over.then(|| Here {
            screen: self.at,
            plan: place::grid(session.view().to_plan(self.at)),
        })
    }

    /// Près du bord, le plan défile sous un objet déplacé ou un cadre, jusqu'à la limite du plan. La vitesse ne dépend pas de la
    /// fluidité.
    fn scroll(&mut self, seconds: f64, session: &mut Session) {
        self.scrolls = false;
        let is_going = match &self.hand {
            Some((_, Hand::Select(hold))) => hold.moves() || hold.frame().is_some(),
            Some((_, Hand::Trace(trace))) => trace.frame().is_some(),
            Some((_, Hand::Size(_))) => session.is_reshaping(),
            _ => false,
        };
        if !is_going {
            return;
        }
        // `under` : ce que montre le plan sous le pointeur, sur le même axe.
        let speed = |place: f64, size: f64, under: f64| {
            let deep = (place - size + EDGE).max(0.0) - (EDGE - place).max(0.0);
            if deep * under > 0.0 && under.abs() >= MAX_COORDINATE {
                return 0.0;
            }
            deep.clamp(-EDGE, EDGE) / EDGE * EDGE_SPEED
        };
        let (size, under) = (session.size(), session.view().to_plan(self.at));
        let (x, y) = (
            speed(self.at.x, size.x, under.x),
            speed(self.at.y, size.y, under.y),
        );
        self.scrolls = x != 0.0 || y != 0.0;
        if self.scrolls {
            let seconds = seconds.clamp(0.0, LONG_FRAME);
            session.pan_by(-x * seconds, -y * seconds);
        }
    }

    fn key_down(
        &mut self,
        chord: Chord,
        repeat: bool,
        session: &mut Session,
        clipboard: &mut Clipboard,
    ) -> Result<Effect, Refused> {
        self.mods = chord.mods;
        if chord.key == Key::Space {
            // Elle ne choisit qu'en se relâchant : d'ici là, elle peut servir de main.
            if !repeat {
                self.space = Some(self.hand.is_some() || chord.mods != Mods::NONE);
            }
            return Ok(Effect::None);
        }
        let Some(line) = shortcuts::find(chord) else {
            return Ok(Effect::None);
        };
        if let Action::Step(arrow) | Action::Resize(arrow) = line.action {
            return self.step(arrow, repeat, chord.mods, session);
        }
        if repeat && !line.repeats {
            return Ok(Effect::None);
        }
        self.run(line.action, chord.mods, session, clipboard)
    }

    fn key_up(&mut self, key: Key, session: &mut Session) -> Result<Effect, Refused> {
        match key {
            Key::Arrow(arrow) => {
                self.arrows.retain(|held| *held != arrow);
                if self.arrows.is_empty() {
                    self.settle(session)?;
                    return Ok(self.stayed.take().map_or(Effect::None, Effect::Say));
                }
            }
            Key::Space => {
                if self.space.take() == Some(false) && self.hand.is_none() {
                    self.settle(session)?;
                    return Ok(self.choose(false, session));
                }
            }
            _ => {}
        }
        Ok(Effect::None)
    }

    /// Une flèche. Tenue, elle garde ce qu'elle faisait au premier appui : le geste ne change pas de sens en route.
    fn step(
        &mut self,
        arrow: Arrow,
        repeat: bool,
        mods: Mods,
        session: &mut Session,
    ) -> Result<Effect, Refused> {
        if self.hand.is_some() {
            return Ok(Effect::None);
        }
        if !self.arrows.contains(&arrow) {
            // Une touche tenue depuis avant un Échap ne recommence rien.
            if repeat {
                return Ok(Effect::None);
            }
            self.arrows.push(arrow);
        }
        let run = match self.run {
            Some(run) => run,
            None if mods.ctrl => {
                session.can_change()?;
                let has_size = session.selected_area().is_some_and(|area| !area.locked);
                let has_size = has_size || session.selected_note().is_some();
                if has_size { Run::Size } else { Run::Nothing }
            }
            None if session.selection().is_empty() => Run::Plan,
            None if session.start_drag(session.with_inside(session.selection()))? => Run::Objects,
            None => Run::Nothing,
        };
        self.run = Some(run);
        let (x, y) = arrow.way();
        let pick = |(plain, shift): (f64, f64)| if mods.shift { shift } else { plain };
        match run {
            Run::Objects => {
                let from = session.dragged().unwrap_or_default();
                let by = pick(STEPS);
                session.drag_to(Point::new(from.x + x * by, from.y + y * by))?;
            }
            Run::Size => {
                let by = pick(STEPS);
                if !note::step(x * by, session) {
                    area::step(Point::new(x * by, y * by), session);
                }
            }
            Run::Plan => {
                let by = pick(SLIDES);
                session.pan_by(-x * by, -y * by);
            }
            Run::Nothing => {}
        }
        Ok(Effect::None)
    }

    /// Entrée ou Espace, sur l'objet qui a le clavier : le choisit, suit un renvoi, y branche le câble en main, ou en fait un bout de la
    /// relation en main.
    fn choose(&mut self, also: bool, session: &mut Session) -> Effect {
        if self.cable.is_none() && self.relating.is_none() {
            let way = session.current().and_then(|id| session.way(id));
            if let Some(way) = way.filter(|_| !also) {
                return Effect::Go(way);
            }
            session.choose_current(also);
            return Effect::None;
        }
        let device = session
            .current()
            .filter(|id| session.document().rank(id).is_some());
        let device = device.cloned();
        match device {
            Some(device) if self.relating.is_some() => self.relate(&device, session),
            Some(device) => self.ask(&device, session),
            None => Effect::None,
        }
    }

    /// Termine ce que font les flèches, avant toute autre action.
    fn settle(&mut self, session: &mut Session) -> Result<(), Refused> {
        self.arrows.clear();
        self.stayed = None;
        match self.run.take() {
            Some(Run::Objects) => {
                let area = session.selected_area().map(|area| area.id.clone());
                let inside = area
                    .iter()
                    .flat_map(|id| session.inside(std::slice::from_ref(id)));
                let locked = area::locked_in(session, &inside.collect::<Vec<_>>(), true);
                let has_moved = session.end_drag()?;
                let area = area.filter(|_| has_moved).and_then(|id| session.area(&id));
                self.stayed = area.and_then(|area| area_texts::stayed(area, &locked, session.version()));
            }
            Some(Run::Size) => area::settle(session)?,
            _ => {}
        }
        Ok(())
    }

    fn run(
        &mut self,
        action: Action,
        mods: Mods,
        session: &mut Session,
        clipboard: &mut Clipboard,
    ) -> Result<Effect, Refused> {
        match action {
            Action::ZoomIn => session.zoom_step(true),
            Action::ZoomOut => session.zoom_step(false),
            Action::ZoomReset => session.zoom_reset(),
            Action::Fit | Action::Measures | Action::Find | Action::NextRegion | Action::PreviousRegion => {
                return Ok(Effect::Window(action));
            }
            _ if action.is_for_files() => return Ok(Effect::Window(action)),
            Action::Cancel => {
                let is_taken = self.cancel(session) == Effect::Taken;
                // Un appui, un effet : le geste abandonné, le câble est encore en main.
                let holds_cable = is_taken && (self.cable.is_some() || self.swap.is_some());
                return Ok(if holds_cable || self.disarm(session) || is_taken {
                    Effect::Taken
                } else {
                    Effect::Window(action)
                });
            }
            _ if self.hand.is_some() => {}
            Action::Step(arrow) | Action::Resize(arrow) => {
                let mods = Mods {
                    ctrl: matches!(action, Action::Resize(_)),
                    ..mods
                };
                self.step(arrow, false, mods, session)?;
                self.settle(session)?;
            }
            _ => {
                self.settle(session)?;
                return self.play(action, mods, session, clipboard);
            }
        }
        Ok(Effect::None)
    }

    /// Ce qui ne se fait pas pendant un geste.
    fn play(
        &mut self,
        action: Action,
        mods: Mods,
        session: &mut Session,
        clipboard: &mut Clipboard,
    ) -> Result<Effect, Refused> {
        if !session.allows(action) {
            return Err(Refused::ReadOnly);
        }
        // Regarder autrement ne repose pas ce que l'on tient.
        if matches!(action, Action::Neighbours | Action::Legend) {
            return Ok(Effect::Window(action));
        }
        if !matches!(action, Action::Copy | Action::PreviousPage | Action::NextPage) {
            self.swap = None;
        }
        let keeps = [
            Action::Choose,
            Action::Copy,
            Action::PreviousPage,
            Action::NextPage,
        ];
        if !keeps.contains(&action) {
            self.relating = None;
        }
        match action {
            Action::Connect | Action::Choose | Action::Copy => {}
            // Le câble est d'abord reposé : il ne partira jamais d'un équipement disparu.
            Action::Undo | Action::Redo => _ = self.drop_cable(session),
            // Au bout des pages, elles ne font rien : la fenêtre range tout si l'on en change.
            Action::PreviousPage | Action::NextPage => return Ok(Effect::Window(action)),
            // Le câble dont un bout était en main n'est pas choisi : une autre action ne vise pas ce qui ne se voyait plus.
            _ => self.cable = None,
        }
        self.traces &= matches!(action, Action::Copy | Action::Area);
        self.writes &= matches!(action, Action::Copy | Action::Text);
        match action {
            Action::Undo => _ = session.undo()?,
            Action::Redo => _ = session.redo()?,
            Action::SelectAll => session.select_all(),
            Action::Delete => {
                let report = session.delete_selection()?;
                let notice = session.with_unseen(texts::removed(&report, session.version()));
                return Ok(notice.map_or(Effect::None, Effect::Say));
            }
            Action::PickSelect | Action::PickHand => {
                self.disarm(session);
                self.tool = if action == Action::PickHand {
                    Tool::Hand
                } else {
                    Tool::Select
                };
            }
            Action::Add | Action::Properties | Action::Bundle | Action::Present => {
                return Ok(Effect::Window(action));
            }
            Action::Insert => return Ok(Effect::Insert(self.here(session))),
            Action::AddSwitch | Action::AddFirewall if session.selection().is_empty() => {
                let is_switch = action == Action::AddSwitch;
                let kind = if is_switch { BY_KEY.0 } else { BY_KEY.1 };
                let at = self.here(session).map(|here| here.plan);
                let notice = place::pose(kyf_catalog::find_or_generic(kind), at, session)?;
                return Ok(notice.map_or(Effect::None, Effect::Say));
            }
            Action::AddSwitch | Action::AddFirewall => {}
            Action::Copy => {
                if let Some(clip) = clipboard.copy(session)? {
                    let (text, notice) = (clip.text(), texts::copied(clip.count()));
                    return Ok(Effect::Copied { text, notice });
                }
            }
            Action::Paste => {
                if clipboard.paste(session)? {
                    return Ok(Effect::Say(texts::pasted(clipboard.left())));
                }
            }
            Action::Duplicate => {
                if let Some(left) = clipboard::duplicate(session)? {
                    return Ok(Effect::Say(texts::duplicated(left)));
                }
            }
            Action::Rename => {
                let area = session.selected_area().map(|area| &area.id);
                let drawn = area.or_else(|| session.selected_note().map(|note| &note.id));
                if let Some(id) = session.selected().map(|device| &device.id).or(drawn) {
                    return Ok(Effect::Rename(id.clone()));
                }
            }
            Action::Area => {
                let sheet = session.sheet();
                if session.selection().iter().any(|id| sheet.device(id).is_some()) {
                    return Ok(self.surround(session));
                }
                let kind = self.pattern.kind;
                self.take_area(kind, session);
                return Ok(Effect::Taken);
            }
            Action::Text => {
                let kind = self.note;
                self.take_note(kind, session);
                return Ok(Effect::Taken);
            }
            Action::Connect if self.cable.is_some() => {}
            Action::Connect => {
                let from = session.selected().map(|device| device.id.clone());
                self.hold_cable(Cable::new(None), session);
                if let Some(from) = from {
                    return Ok(self.ask(&from, session));
                }
            }
            Action::Relate => return Ok(self.take_relation(self.word(), false, session)),
            Action::Choose => return Ok(self.choose(mods.adds(), session)),
            Action::OpenMenu => {
                if let Some(at) = menu_place(session) {
                    return Ok(Effect::Menu { at });
                }
            }
            Action::Step(_)
            | Action::Resize(_)
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::ZoomReset
            | Action::Fit
            | Action::PreviousPage
            | Action::NextPage
            | Action::Neighbours
            | Action::Legend
            | Action::Measures
            | Action::NextRegion
            | Action::PreviousRegion
            | Action::Find
            | Action::Cancel
            | Action::New
            | Action::Open
            | Action::Save
            | Action::SaveAs
            | Action::CloseTab
            | Action::ReopenTab
            | Action::NextTab
            | Action::PreviousTab
            | Action::TabEarlier
            | Action::TabLater
            | Action::Settings => {}
        }
        Ok(Effect::None)
    }
}

/// La zone qui vient d'arriver : son nom est prêt à être remplacé.
fn named(done: Result<Option<ObjectId>, Refused>) -> Effect {
    match done {
        Ok(area) => area.map_or(Effect::None, Effect::Rename),
        Err(refused) => Effect::Failed(refused),
    }
}

/// Le menu demandé au clavier s'ouvre sous l'objet qui l'a, choisi d'abord s'il ne l'était pas ; sinon sous le premier choisi. La
/// vue glisse pour montrer l'objet ; d'un câble qui dépasse encore, c'est le point de l'écran le plus proche.
fn menu_place(session: &mut Session) -> Option<Point> {
    let current = session.current().cloned();
    let id: ObjectId = current.or_else(|| session.selection().first().cloned())?;
    if !session.is_selected(&id) {
        session.choose(&id);
    }
    session.show(&id, Insets::default());
    let (place, size) = (session.place(&id)?, session.size());
    Some(Point::new(
        place.center().x.max(0.0).min(size.x),
        place.max.y.max(0.0).min(size.y),
    ))
}
