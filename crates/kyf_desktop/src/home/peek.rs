//! Quand l'aperçu s'ouvre, passe d'une ligne à l'autre et se ferme (planche 3A).

use super::Key;
use eframe::egui::{Pos2, Rect};

/// Le temps à rester sur une ligne avant qu'il s'ouvre, en secondes.
pub const WAIT: f64 = 0.5;
/// Le temps laissé pour aller de la ligne à l'aperçu, hors de l'une et de l'autre.
const AWAY: f64 = 0.25;
/// Le temps laissé pour couper d'autres lignes en allant vers lui.
const CROSS: f64 = 0.3;
/// En dessous de ce chemin, la main tremble : la souris n'a pas bougé.
const STILL: f32 = 3.0;

/// Où l'on en est à cette image.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    /// L'heure.
    pub time: f64,
    /// La souris, si elle est dans la fenêtre.
    pub pointer: Option<Pos2>,
    /// La ligne sous elle.
    pub over: Option<Key>,
    /// Elle est sur l'aperçu.
    pub is_on_it: bool,
    /// La ligne qui a le clavier.
    pub focused: Option<Key>,
    /// Le clavier est dans l'aperçu.
    pub is_in_it: bool,
    /// On vient de se servir du clavier.
    pub is_keyed: bool,
    /// Autre chose a la parole : un menu, une question, un défilement.
    pub is_blocked: bool,
}

/// L'aperçu, d'une image à l'autre.
#[derive(Debug, Default)]
pub struct Peek {
    /// La ligne montrée.
    open: Option<Key>,
    /// La ligne où l'on attend, depuis quand, et où était la souris.
    rests: Option<(Key, f64, Option<Pos2>)>,
    /// Depuis quand on n'est plus ni sur la ligne ni sur l'aperçu, ou sur une autre ligne en chemin vers lui.
    leaves: Option<f64>,
    /// Échap l'a fermé sur cette ligne : il ne revient pas tant qu'on y reste.
    closed: Option<Key>,
    /// Le clavier mène, et non la souris.
    is_keyed: bool,
    /// La souris à l'image d'avant.
    before: Option<Pos2>,
    /// On vient d'arriver : il ne s'ouvre pas tant que rien n'a bougé. La souris à la première image.
    arrives: Option<Option<Option<Pos2>>>,
    /// Sa place à l'écran, et s'il est à côté de la liste : on y va alors en coupant d'autres lignes.
    pub place: Option<(Rect, bool)>,
}

impl Peek {
    /// La ligne à montrer.
    pub fn shown(&self) -> Option<Key> {
        self.open
    }

    /// Échap. Faux s'il n'y avait rien à fermer.
    pub fn dismiss(&mut self) -> bool {
        let Some(open) = self.open.take() else {
            // Un second Échap ne le fait pas revenir.
            return false;
        };
        self.closed = Some(open);
        (self.rests, self.leaves, self.place) = (None, None, None);
        true
    }

    /// On arrive à l'accueil : une souris ou un clavier déjà sur une ligne ne l'ouvre pas.
    pub fn arrive(&mut self) {
        *self = Self::default();
        self.arrives = Some(None);
    }

    /// Oublie tout : on quitte l'accueil, ou la liste change.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Avance d'une image. Rend dans combien de secondes revenir, sans autre événement.
    pub fn turn(&mut self, now: &Now) -> Option<f64> {
        let before = std::mem::replace(&mut self.before, now.pointer);
        let moved = before.zip(now.pointer).is_some_and(|(before, at)| before != at);
        if now.is_blocked {
            (self.open, self.rests, self.leaves, self.place) = (None, None, None, None);
            return None;
        }
        if let Some(first) = &mut self.arrives {
            let first = *first.get_or_insert(now.pointer);
            if !now.is_keyed && (now.pointer.is_none() || now.pointer == first) {
                return None;
            }
            self.arrives = None;
        }
        // Le dernier dont on s'est servi mène : une souris posée sur la liste ne gêne pas les flèches.
        if now.is_keyed {
            self.is_keyed = true;
        } else if moved {
            self.is_keyed = false;
        }
        let (on, is_inside) = if self.is_keyed {
            (now.focused, now.is_in_it)
        } else {
            (now.over, now.is_on_it)
        };
        if self.open.is_some() && is_inside {
            self.leaves = None;
            return None;
        }
        if self.closed.is_some() && self.closed != on {
            self.closed = None;
        }
        let Some(on) = on else {
            self.rests = None;
            // Au clavier, sortir de la liste le ferme tout de suite. À la souris, il faut le temps de le rejoindre.
            return self.leave(now.time, if self.is_keyed { 0.0 } else { AWAY });
        };
        match self.open {
            Some(open) if open == on => {
                self.leaves = None;
                None
            }
            Some(_) => {
                let goes = !self.is_keyed && self.heads_for_it(before, now.pointer);
                if goes || self.leaves.is_some() && !moved {
                    let since = *self.leaves.get_or_insert(now.time);
                    let left = since + CROSS - now.time;
                    if left > 0.0 {
                        return Some(left);
                    }
                }
                (self.open, self.leaves) = (Some(on), None);
                None
            }
            None if self.closed == Some(on) => None,
            None => {
                let is_still = |from: Option<Pos2>| match from.zip(now.pointer) {
                    Some((from, at)) => self.is_keyed || from.distance(at) <= STILL,
                    None => true,
                };
                let since = match self.rests {
                    Some((key, since, from)) if key == on && is_still(from) => since,
                    _ => {
                        self.rests = Some((on, now.time, now.pointer));
                        now.time
                    }
                };
                let left = since + WAIT - now.time;
                if left > 0.0 {
                    return Some(left);
                }
                (self.open, self.rests) = (Some(on), None);
                None
            }
        }
    }

    fn leave(&mut self, time: f64, after: f64) -> Option<f64> {
        self.open?;
        let since = *self.leaves.get_or_insert(time);
        let left = since + after - time;
        if left > 0.0 {
            return Some(left);
        }
        (self.open, self.leaves, self.place) = (None, None, None);
        None
    }

    /// Vrai si la souris va vers l'aperçu : elle reste dans le triangle entre sa place d'avant et le bord le plus proche.
    fn heads_for_it(&self, from: Option<Pos2>, to: Option<Pos2>) -> bool {
        let Some(((place, true), (from, to))) = self.place.zip(from.zip(to)) else {
            return false;
        };
        let edge = if from.x > place.right() {
            place.right()
        } else {
            place.left()
        };
        let (way, step) = (edge - from.x, to.x - from.x);
        if step * way <= 0.0 {
            return false;
        }
        let share = step / way;
        let (high, low) = (place.top() - from.y, place.bottom() - from.y);
        ((high * share)..=(low * share)).contains(&(to.y - from.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use kyf_app::files::RecentId;
    use std::path::Path;

    fn row(name: &str) -> Key {
        Key::File(RecentId::of(Path::new(name)))
    }

    fn at(time: f64, over: Option<Key>, x: f32, y: f32) -> Now {
        Now {
            time,
            pointer: Some(pos2(x, y)),
            over,
            ..Now::default()
        }
    }

    fn open() -> Peek {
        let mut peek = Peek::default();
        assert_eq!(peek.turn(&at(0.0, Some(row("A")), 600.0, 100.0)), Some(WAIT));
        assert_eq!(peek.turn(&at(0.5, Some(row("A")), 600.0, 100.0)), None);
        assert_eq!(peek.shown(), Some(row("A")));
        peek.place = Some((Rect::from_min_max(pos2(8.0, 200.0), pos2(392.0, 500.0)), true));
        peek
    }

    /// Au retour, la souris est déjà sur une ligne, et le clavier sur une autre.
    #[test]
    fn il_ne_s_ouvre_pas_seul_a_l_arrivee() {
        let mut peek = Peek::default();
        peek.arrive();
        let mut now = at(0.0, Some(row("A")), 600.0, 100.0);
        now.focused = Some(row("B"));
        for time in [0.0, 1.0, 9.0] {
            now.time = time;
            assert_eq!(peek.turn(&now), None);
            assert_eq!(peek.shown(), None);
        }
        now.pointer = Some(pos2(601.0, 100.0));
        assert_eq!(peek.turn(&now), Some(WAIT));
        now.time += WAIT;
        peek.turn(&now);
        assert_eq!(peek.shown(), Some(row("A")));
    }

    #[test]
    fn il_attend_une_demi_seconde_sans_bouger() {
        let mut peek = Peek::default();
        peek.turn(&at(0.0, Some(row("A")), 600.0, 100.0));
        assert_eq!(
            peek.turn(&at(0.4, Some(row("A")), 620.0, 100.0)),
            Some(WAIT),
            "on a bougé"
        );
        let left = peek
            .turn(&at(0.8, Some(row("A")), 621.0, 101.0))
            .unwrap_or_default();
        assert!((left - 0.1).abs() < 1e-9, "la main tremble");
        peek.turn(&at(0.9, Some(row("A")), 621.0, 101.0));
        assert_eq!(peek.shown(), Some(row("A")));
    }

    #[test]
    fn ensuite_il_suit_d_une_ligne_a_l_autre_sans_attendre() {
        let mut peek = open();
        peek.turn(&at(0.6, Some(row("B")), 600.0, 150.0));
        assert_eq!(peek.shown(), Some(row("B")));
    }

    #[test]
    fn aller_vers_lui_ne_change_pas_de_ligne() {
        let mut peek = open();
        // En biais, on coupe la ligne row("B").
        assert!(peek.turn(&at(0.6, Some(row("B")), 540.0, 150.0)).is_some());
        assert_eq!(peek.shown(), Some(row("A")));
        // Entre la liste et lui, puis dessus : il reste.
        peek.turn(&at(0.65, None, 396.0, 260.0));
        let mut on_it = at(0.7, None, 390.0, 262.0);
        on_it.is_on_it = true;
        assert_eq!(peek.turn(&on_it), None);
        assert_eq!(peek.shown(), Some(row("A")));
        // On en sort : il se ferme, après un instant.
        assert!(peek.turn(&at(0.8, None, 396.0, 262.0)).is_some());
        peek.turn(&at(1.1, None, 396.0, 262.0));
        assert_eq!(peek.shown(), None);
    }

    #[test]
    fn s_arreter_en_chemin_montre_la_ligne_ou_l_on_est() {
        let mut peek = open();
        assert!(peek.turn(&at(0.6, Some(row("B")), 540.0, 150.0)).is_some());
        let left = peek.turn(&at(0.7, Some(row("B")), 540.0, 150.0));
        assert!(left.is_some_and(|left| left < CROSS));
        peek.turn(&at(0.95, Some(row("B")), 540.0, 150.0));
        assert_eq!(peek.shown(), Some(row("B")));
    }

    #[test]
    fn echap_le_ferme_tant_qu_on_reste_sur_la_ligne() {
        let mut peek = open();
        assert!(peek.dismiss());
        assert!(!peek.dismiss(), "un second Échap ne fait rien");
        assert_eq!(peek.turn(&at(9.0, Some(row("A")), 600.0, 100.0)), None);
        assert_eq!(peek.shown(), None);
        // Ailleurs, il revient, après une demi-seconde.
        assert_eq!(peek.turn(&at(9.1, Some(row("B")), 600.0, 150.0)), Some(WAIT));
    }

    #[test]
    fn au_clavier_la_souris_posee_ne_compte_plus() {
        let mut peek = open();
        let key = |time, focused, is_keyed| Now {
            focused,
            is_keyed,
            ..at(time, Some(row("A")), 600.0, 100.0)
        };
        peek.turn(&key(0.6, Some(row("B")), true));
        assert_eq!(peek.shown(), Some(row("B")));
        peek.turn(&key(0.7, Some(row("B")), false));
        assert_eq!(peek.shown(), Some(row("B")), "la souris n'a pas bougé");
        peek.turn(&key(0.8, None, false));
        assert_eq!(peek.shown(), None, "le clavier est sorti de la liste");
    }

    #[test]
    fn un_menu_ou_une_question_le_ferme() {
        let mut peek = open();
        let mut blocked = at(0.6, Some(row("A")), 600.0, 100.0);
        blocked.is_blocked = true;
        assert_eq!(peek.turn(&blocked), None);
        assert_eq!(peek.shown(), None);
    }
}
