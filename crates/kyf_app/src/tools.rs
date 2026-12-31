//! Les outils : ce que font la souris et le clavier sur le plan. Rien ici ne connaît la fenêtre.
//!
//! La fenêtre traduit ses événements en [`Input`], dans leur ordre, puis finit chaque image par un [`Input::Tick`]. Elle fait ce
//! que demande l'[`Effect`] rendu, et rien d'autre.
//!
//! Un geste retient des identifiants et des places de départ : chaque image repart d'elles, jamais de l'image d'avant.

mod hand;
mod magnet;
mod select;

pub use magnet::{GRID, MAGNET};
pub use select::START;

use crate::session::{Insets, Refused, Session};
use crate::shortcuts::{self, Action, Arrow, Chord, Key, Mods};
use crate::texts::{self, Notice};
use hand::Pan;
use kyf_model::{MAX_COORDINATE, ObjectId};
use kyf_scene::{Point, Rect};
use select::Hold;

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
    /// Faire ce que seule la fenêtre sait faire.
    Window(Action),
    /// Un défaut du programme : rien n'a changé.
    Failed(Refused),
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
}

/// Ce que fait un bouton tenu.
enum Hand {
    Pan(Pan),
    Select(Hold),
    /// Le bouton droit : le menu s'ouvre quand il se relâche.
    Menu(Point),
    /// L'appui a tout fait.
    Nothing,
}

/// Ce que font les flèches tenues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    /// Elles déplacent ce qui est choisi : un seul pas à annuler, au relâchement.
    Objects,
    /// Elles font glisser le plan.
    Plan,
    /// Elles n'ont rien à déplacer.
    Nothing,
}

/// L'outil en main, et le geste en cours. Il y en a un pour toute la fenêtre.
#[derive(Default)]
pub struct Tools {
    tool: Tool,
    /// Le bouton qui a commencé, et ce qu'il fait. Les autres sont ignorés jusqu'à ce qu'il se relâche.
    hand: Option<(Button, Hand)>,
    /// Où est le pointeur, et ce qui était tenu avec lui.
    at: Point,
    mods: Mods,
    /// Les flèches tenues, et ce qu'elles font.
    arrows: Vec<Arrow>,
    run: Option<Run>,
    /// Espace est tenue. Vrai si elle a servi de main : elle ne choisit alors rien.
    space: Option<bool>,
    scrolls: bool,
}

impl Tools {
    /// L'outil en main.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// Vrai pendant un geste de la souris. Rien ne se survole alors.
    pub fn is_busy(&self) -> bool {
        self.hand.is_some()
    }

    /// Vrai si le plan défile tout seul, près du bord : il faut une autre image.
    pub fn scrolls(&self) -> bool {
        self.scrolls
    }

    /// La forme du pointeur.
    pub fn cursor(&self) -> Cursor {
        match &self.hand {
            Some((_, Hand::Pan(_))) => Cursor::Closed,
            Some((_, Hand::Select(hold))) if hold.moves() => Cursor::Move,
            None if self.is_hand() => Cursor::Open,
            _ => Cursor::Arrow,
        }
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
            _ => [None, None],
        };
        guides.into_iter().flatten()
    }

    fn is_hand(&self) -> bool {
        self.tool == Tool::Hand || self.space.is_some()
    }

    /// Prend un événement.
    pub fn handle(&mut self, input: Input, session: &mut Session) -> Effect {
        let done = match input {
            Input::Press { at, button, mods } => self.press(at, button, mods, session),
            Input::Move { at } => {
                self.at = at;
                self.follow(session)
            }
            Input::Release { at, button, mods } => {
                if self.hand.as_ref().is_some_and(|(own, _)| *own == button) {
                    (self.at, self.mods) = (at, mods);
                    self.release(session)
                } else {
                    Ok(Effect::None)
                }
            }
            Input::KeyDown { chord, repeat } => self.key_down(chord, repeat, session),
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
    pub fn act(&mut self, action: Action, session: &mut Session) -> Effect {
        let done = self.run(action, Mods::NONE, session);
        done.unwrap_or_else(Effect::Failed)
    }

    /// Abandonne tout geste. Rien n'a changé dans le document, et le choix est celui d'avant le cadre. Espace, si elle est tenue,
    /// ne choisira rien.
    fn cancel(&mut self, session: &mut Session) -> Effect {
        self.scrolls = false;
        self.space = self.space.map(|_| true);
        self.arrows.clear();
        let run = self.run.take();
        let hand = self.hand.take();
        let is_taken = hand.is_some() || run == Some(Run::Objects);
        if let Some((_, Hand::Select(hold))) = hand {
            hold.cancel(session);
        }
        session.cancel_drag();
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
        (self.at, self.mods) = (at, mods);
        let hand = match button {
            Button::Middle => Hand::Pan(Pan::new(at)),
            Button::Primary if self.is_hand() => {
                self.space = self.space.map(|_| true);
                Hand::Pan(Pan::new(at))
            }
            Button::Primary => select::press(at, mods, session).map_or(Hand::Nothing, Hand::Select),
            Button::Secondary => {
                if select::pick(at, session) {
                    Hand::Menu(at)
                } else {
                    Hand::Nothing
                }
            }
        };
        self.hand = Some((button, hand));
        Ok(Effect::None)
    }

    fn follow(&mut self, session: &mut Session) -> Result<Effect, Refused> {
        match &mut self.hand {
            Some((_, Hand::Pan(pan))) => pan.follow(self.at, session),
            Some((_, Hand::Select(hold))) => hold.follow(self.at, self.mods, session)?,
            Some((_, Hand::Menu(_) | Hand::Nothing)) | None => {}
        }
        Ok(Effect::None)
    }

    fn release(&mut self, session: &mut Session) -> Result<Effect, Refused> {
        self.follow(session)?;
        self.scrolls = false;
        match self.hand.take() {
            Some((_, Hand::Select(hold))) => hold.release(session)?,
            Some((_, Hand::Menu(at))) => return Ok(Effect::Menu { at }),
            Some((_, Hand::Pan(_) | Hand::Nothing)) | None => {}
        }
        Ok(Effect::None)
    }

    /// Près du bord, le plan défile sous un objet déplacé ou un cadre, jusqu'à la limite du plan. La vitesse ne dépend pas de la
    /// fluidité.
    fn scroll(&mut self, seconds: f64, session: &mut Session) {
        self.scrolls = false;
        let Some((_, Hand::Select(hold))) = &self.hand else {
            return;
        };
        if !hold.moves() && hold.frame().is_none() {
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

    fn key_down(&mut self, chord: Chord, repeat: bool, session: &mut Session) -> Result<Effect, Refused> {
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
        if let Action::Step(arrow) = line.action {
            return self.step(arrow, repeat, chord.mods, session);
        }
        if repeat && !line.repeats {
            return Ok(Effect::None);
        }
        self.run(line.action, chord.mods, session)
    }

    fn key_up(&mut self, key: Key, session: &mut Session) -> Result<Effect, Refused> {
        match key {
            Key::Arrow(arrow) => {
                self.arrows.retain(|held| *held != arrow);
                if self.arrows.is_empty() {
                    self.settle(session)?;
                }
            }
            Key::Space => {
                if self.space.take() == Some(false) && self.hand.is_none() {
                    self.settle(session)?;
                    session.choose_current(false);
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
            None if session.selection().is_empty() => Run::Plan,
            None if session.start_drag(session.selection().to_vec())? => Run::Objects,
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
            Run::Plan => {
                let by = pick(SLIDES);
                session.pan_by(-x * by, -y * by);
            }
            Run::Nothing => {}
        }
        Ok(Effect::None)
    }

    /// Termine ce que font les flèches, avant toute autre action.
    fn settle(&mut self, session: &mut Session) -> Result<(), Refused> {
        self.arrows.clear();
        if self.run.take() == Some(Run::Objects) {
            session.end_drag()?;
        }
        Ok(())
    }

    fn run(&mut self, action: Action, mods: Mods, session: &mut Session) -> Result<Effect, Refused> {
        match action {
            Action::ZoomIn => session.zoom_step(true),
            Action::ZoomOut => session.zoom_step(false),
            Action::ZoomReset => session.zoom_reset(),
            Action::Fit | Action::Measures => return Ok(Effect::Window(action)),
            Action::Cancel => {
                return Ok(match self.cancel(session) {
                    Effect::Taken => Effect::Taken,
                    _ => Effect::Window(action),
                });
            }
            _ if self.hand.is_some() => {}
            Action::Step(arrow) => {
                self.step(arrow, false, mods, session)?;
                self.settle(session)?;
            }
            _ => {
                self.settle(session)?;
                return self.play(action, mods, session);
            }
        }
        Ok(Effect::None)
    }

    /// Ce qui ne se fait pas pendant un geste.
    fn play(&mut self, action: Action, mods: Mods, session: &mut Session) -> Result<Effect, Refused> {
        match action {
            Action::Undo => _ = session.undo()?,
            Action::Redo => _ = session.redo()?,
            Action::SelectAll => session.select_all(),
            Action::Delete => {
                let report = session.delete_selection()?;
                let notice = texts::removed(&report, session.version());
                return Ok(notice.map_or(Effect::None, Effect::Say));
            }
            Action::PickSelect => self.tool = Tool::Select,
            Action::PickHand => self.tool = Tool::Hand,
            Action::Choose => session.choose_current(mods.adds()),
            Action::OpenMenu => {
                if let Some(at) = menu_place(session) {
                    return Ok(Effect::Menu { at });
                }
            }
            Action::Step(_)
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::ZoomReset
            | Action::Fit
            | Action::Measures
            | Action::Cancel => {}
        }
        Ok(Effect::None)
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
