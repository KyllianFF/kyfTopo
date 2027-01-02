//! Le survol et le choix à l'écran : les valeurs de la planche 1E, et leur passage de l'une à l'autre.
//!
//! Ce qui ressort vient de [`Focus`]. Ici, chaque changement prend un instant, puis plus rien ne bouge.

use eframe::egui::{Vec2, vec2};
use kyf_app::focus::{Focus, Mark, Target};
use kyf_app::plan::Plan;
use kyf_scene::Token;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// Durée d'un changement, en secondes.
const LENGTH: f64 = 0.12;
/// Le plan attend ce temps avant de pâlir ou de revenir : il ne clignote pas quand le pointeur le traverse.
const WAIT: f64 = 0.06;
/// Ce que gagne un câble de ce qui est survolé ou choisi, en pixels.
pub const CABLE: f64 = 1.5;
/// L'écart entre un carré de loin et son cadre, puis l'épaisseur de celui-ci, en pixels.
pub const FRAME: (f32, f32) = (3.5, 1.5);

/// Combien il y a de marques.
pub const MARKS: usize = Mark::ALL.len();

/// Ce qu'un élément pâli garde de sa couleur ; le reste est celle du plan.
pub mod kept {
    /// Une icône ou un câble.
    pub const DRAWING: f32 = 0.35;
    /// Un petit carré, vu de loin.
    pub const SQUARE: f32 = 0.5;
    /// Un nom : il se lit encore.
    pub const NAME: f32 = 0.8;
}

/// Le relief d'une marque, en pixels d'écran à tous les zooms.
pub struct Style {
    /// Le filet de la couleur du plan, contre l'icône.
    pub gap: f32,
    /// Le liseré, autour du filet.
    pub line: f32,
    /// La couleur du liseré.
    pub token: Token,
    /// Où tombe la même forme, pleine, et la part de la couleur dans celle-ci. `None` : il n'y en a pas.
    pub shadow: Option<(Vec2, f32)>,
    /// De combien l'icône se soulève.
    pub lift: Vec2,
}

/// Le relief de chaque marque.
pub const fn style(mark: Mark) -> Style {
    match mark {
        Mark::Neighbour => Style {
            gap: 1.0,
            line: 1.0,
            token: Token::Text,
            shadow: None,
            lift: vec2(0.0, 0.0),
        },
        Mark::Hovered => Style {
            gap: 1.0,
            line: 1.5,
            token: Token::Text,
            shadow: Some((vec2(2.5, 3.0), 0.4)),
            lift: vec2(-1.0, -2.0),
        },
        Mark::Selected => Style {
            gap: 1.0,
            line: 2.25,
            token: Token::Selection,
            shadow: Some((vec2(4.0, 5.0), 0.55)),
            lift: vec2(-2.0, -3.0),
        },
        // Le relief de ce qui est choisi, à l'encre : le magenta reste à ce qui est choisi, et au clavier.
        Mark::Plugged => Style {
            token: Token::Text,
            ..style(Mark::Selected)
        },
    }
}

/// Une valeur entre 0 et 1 qui va d'un point à un autre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fade {
    from: f32,
    to: f32,
    start: f64,
    end: f64,
}

impl Fade {
    /// Part de là où elle en est. Ne change rien si elle y va déjà.
    fn aim(&mut self, to: f32, now: f64, wait: f64, length: f64) {
        if self.to != to {
            *self = Self {
                from: self.value(now),
                to,
                start: now + wait,
                end: now + wait + length,
            };
        }
    }

    fn value(&self, now: f64) -> f32 {
        if now >= self.end {
            return self.to;
        }
        if now <= self.start {
            return self.from;
        }
        // Vite d'abord, puis doucement.
        let left = 1.0 - (now - self.start) / (self.end - self.start);
        self.from + (self.to - self.from) * (1.0 - left * left * left) as f32
    }

    /// Le temps avant la prochaine image à peindre ; `None` si plus rien ne bouge.
    fn next(&self, now: f64) -> Option<f64> {
        (now < self.end && self.from != self.to).then(|| (self.start - now).max(0.0))
    }
}

/// La marque d'un équipement à cet instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raised {
    /// La part de chaque marque, dans l'ordre de [`Mark::ALL`].
    pub shares: [f32; MARKS],
    /// Vrai si elle ne change plus.
    pub settled: bool,
}

/// Les mêmes valeurs, rangées sous leur nouvelle clé. Ce qui n'en a plus est oublié.
fn moved<K: Eq + Hash, T>(all: &mut HashMap<K, T>, to: impl Fn(K) -> Option<K>) -> HashMap<K, T> {
    let all = all.drain();
    all.filter_map(|(key, value)| Some((to(key)?, value))).collect()
}

/// L'état du relief d'une image à l'autre.
#[derive(Default)]
pub struct Relief {
    /// Le plan de la dernière image : tous les rangs sont les siens.
    plan: Option<Arc<Plan>>,
    focus: Arc<Focus>,
    now: f64,
    devices: HashMap<usize, [Fade; MARKS]>,
    cables: HashMap<usize, Fade>,
    /// Les traits des renvois.
    exits: HashMap<usize, Fade>,
    /// Le pâlissement de ce qui n'a pas le sien.
    rest: Fade,
    /// Celui de ce qui ressort, ou qui ressortait il y a un instant.
    own: HashMap<Target, Fade>,
    /// L'arrivée des étiquettes révélées, par ce dont elles parlent.
    revealed: HashMap<Target, Fade>,
    /// Ce dont une bulle donne le texte entier, et son arrivée.
    bubble: Option<(Target, Fade)>,
    /// Ce qu'un déplacement a touché : ses étiquettes sont effacées tant qu'il dure.
    hidden: Arc<HashSet<Target>>,
    /// Leur retour, avec le plan suivant.
    back: Fade,
}

impl Relief {
    /// Un autre plan est à l'écran : ce qui y est encore continue son changement, le reste est oublié. Un équipement qui y arrive déjà
    /// choisi l'était à l'image d'avant, sans lui : son relief est entier.
    fn follow(&mut self, plan: &Arc<Plan>, focus: &Focus) {
        let before = self.plan.replace(Arc::clone(plan));
        let Some(before) = before.filter(|before| !Arc::ptr_eq(before, plan)) else {
            return;
        };
        let since = plan.since(&before);
        let device = |rank| match since(Target::Device(rank))? {
            Target::Device(rank) => Some(rank),
            Target::Cable(_)
            | Target::Cables(_)
            | Target::Exit(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        };
        let cable = |rank| match since(Target::Cable(rank))? {
            Target::Cable(rank) => Some(rank),
            Target::Device(_)
            | Target::Cables(_)
            | Target::Exit(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        };
        let exit = |rank| match since(Target::Exit(rank))? {
            Target::Exit(rank) => Some(rank),
            Target::Device(_)
            | Target::Cable(_)
            | Target::Cables(_)
            | Target::Relation(_)
            | Target::Area(_)
            | Target::Note(_) => None,
        };
        self.devices = moved(&mut self.devices, device);
        let is_new = |rank: usize| {
            let device = plan.document().devices().get(rank);
            device.is_some_and(|device| before.document().rank(&device.id).is_none())
        };
        for (rank, mark) in focus.devices() {
            if mark == Mark::Selected && is_new(rank) {
                let whole = Mark::ALL.map(|own| {
                    let to = if own == mark { 1.0 } else { 0.0 };
                    Fade {
                        from: to,
                        to,
                        ..Fade::default()
                    }
                });
                self.devices.insert(rank, whole);
            }
        }
        self.cables = moved(&mut self.cables, cable);
        self.exits = moved(&mut self.exits, exit);
        self.own = moved(&mut self.own, &since);
        self.revealed = moved(&mut self.revealed, &since);
        if !self.hidden.is_empty() {
            self.hidden = Arc::new(self.hidden.iter().filter_map(|target| since(*target)).collect());
        }
        let bubble = self.bubble.take();
        self.bubble = bubble.and_then(|(target, fade)| Some((since(target)?, fade)));
    }

    /// Suit ce qui ressort de ce plan. `still` : tout d'un coup, l'utilisateur ne veut pas d'animations.
    pub fn update(&mut self, plan: &Arc<Plan>, focus: &Arc<Focus>, now: f64, still: bool) {
        self.follow(plan, focus);
        self.now = now;
        if Arc::ptr_eq(&self.focus, focus) {
            return;
        }
        self.focus = Arc::clone(focus);
        let length = if still { 0.0 } else { LENGTH };
        let goal = |on: bool| if on { 1.0 } else { 0.0 };

        for (rank, _) in focus.devices() {
            self.devices.entry(rank).or_default();
        }
        for (rank, fades) in &mut self.devices {
            for (fade, mark) in fades.iter_mut().zip(Mark::ALL) {
                fade.aim(goal(focus.mark(*rank) == Some(mark)), now, 0.0, length);
            }
        }
        for rank in focus.cables() {
            self.cables.entry(rank).or_default();
        }
        for (rank, fade) in &mut self.cables {
            fade.aim(goal(focus.keeps(Target::Cable(*rank))), now, 0.0, length);
        }

        for target in focus.kept() {
            if let Target::Exit(rank) = target {
                self.exits.entry(rank).or_default();
            }
        }
        for (rank, fade) in &mut self.exits {
            fade.aim(goal(focus.keeps(Target::Exit(*rank))), now, 0.0, length);
        }

        let rest = goal(focus.fades());
        let before = self.rest;
        for target in focus.kept() {
            self.own.entry(target).or_insert(before);
        }
        for (target, fade) in &mut self.own {
            if focus.keeps(*target) {
                fade.aim(0.0, now, 0.0, length);
            } else {
                fade.aim(rest, now, WAIT, length);
            }
        }
        self.rest.aim(rest, now, WAIT, length);
        self.prune();
    }

    /// Suit les étiquettes révélées : une nouvelle arrive en douceur, celle qui part s'en va d'un coup, pour ne rien
    /// laisser devant ce qui revient. `bubble` : ce qui montre son texte entier.
    pub fn reveal(&mut self, targets: impl Iterator<Item = Target>, bubble: Option<Target>, still: bool) {
        let (now, length) = (self.now, if still { 0.0 } else { LENGTH });
        let arrive = |wait: f64| {
            let mut fade = Fade::default();
            fade.aim(1.0, now, if still { 0.0 } else { wait }, length);
            fade
        };
        let before = std::mem::take(&mut self.revealed);
        for target in targets {
            let fade = before.get(&target).copied().unwrap_or_else(|| arrive(0.0));
            self.revealed.insert(target, fade);
        }
        self.bubble = bubble.map(|target| match self.bubble {
            Some((other, fade)) if other == target => (target, fade),
            // Le pointeur qui traverse le plan n'en ouvre pas.
            _ => (target, arrive(WAIT)),
        });
    }

    /// Suit ce qui n'est plus à sa place. Quand tout y est de nouveau, les étiquettes des câbles touchés reviennent en douceur.
    pub fn hide(&mut self, aside: &Arc<HashSet<Target>>, still: bool) {
        if !aside.is_empty() {
            self.hidden = Arc::clone(aside);
            self.back = Fade::default();
        } else if !self.hidden.is_empty() {
            let length = if still { 0.0 } else { LENGTH };
            self.back.aim(1.0, self.now, 0.0, length);
            if self.back.next(self.now).is_none() {
                self.hidden = Arc::default();
            }
        }
    }

    /// La part visible d'une étiquette du plan. Le nom d'un équipement a suivi son équipement : il ne revient pas.
    pub fn written(&self, target: Option<Target>) -> f32 {
        match target {
            Some(target @ (Target::Cable(_) | Target::Cables(_))) if self.hidden.contains(&target) => {
                self.back.value(self.now)
            }
            _ => 1.0,
        }
    }

    /// La part visible d'une étiquette révélée.
    pub fn arrived(&self, target: Target) -> f32 {
        let fade = self.revealed.get(&target);
        fade.map_or(1.0, |fade| fade.value(self.now))
    }

    /// Ce qui reste d'une étiquette que d'autres couvrent.
    pub fn uncovered(&self) -> f32 {
        let values = self.revealed.values().map(|fade| fade.value(self.now));
        1.0 - values.fold(1.0, f32::min)
    }

    /// La part visible de la bulle.
    pub fn bubble(&self) -> f32 {
        self.bubble.map_or(0.0, |(_, fade)| fade.value(self.now))
    }

    /// Oublie ce qui est revenu au repos : l'état ne grandit pas au fil des survols.
    fn prune(&mut self) {
        let now = self.now;
        let idle = |fade: &Fade| fade.next(now).is_none() && fade.to == 0.0;
        self.devices.retain(|_, fades| !fades.iter().all(idle));
        self.cables.retain(|_, fade| !idle(fade));
        self.exits.retain(|_, fade| !idle(fade));
        let rest = self.rest;
        self.own.retain(|_, fade| {
            let same = fade.to == rest.to && fade.next(now).is_none() && rest.next(now).is_none();
            !same
        });
    }

    /// Le temps avant la prochaine image à peindre ; `None` au repos.
    pub fn next(&self) -> Option<f64> {
        let devices = self.devices.values().flatten();
        devices
            .chain(self.cables.values())
            .chain(self.exits.values())
            .chain(self.own.values())
            .chain(self.revealed.values())
            .chain(self.bubble.iter().map(|(_, fade)| fade))
            .chain([&self.rest, &self.back])
            .filter_map(|fade| fade.next(self.now))
            .min_by(f64::total_cmp)
    }

    /// La marque d'un équipement, s'il en a une.
    pub fn raised(&self, target: Option<Target>) -> Option<Raised> {
        let Some(Target::Device(rank)) = target else {
            return None;
        };
        let fades = self.devices.get(&rank)?;
        let shares = fades.map(|fade| fade.value(self.now));
        shares.iter().any(|share| *share > 0.0).then(|| Raised {
            shares,
            settled: fades.iter().all(|fade| fade.next(self.now).is_none()),
        })
    }

    /// Ce qu'un câble gagne en épaisseur, en pixels.
    pub fn extra(&self, target: Option<Target>) -> f64 {
        let fade = match target {
            Some(Target::Cable(rank)) => self.cables.get(&rank),
            Some(Target::Exit(rank)) => self.exits.get(&rank),
            _ => None,
        };
        fade.map_or(0.0, |fade| CABLE * f64::from(fade.value(self.now)))
    }

    /// À quel point un élément est pâle : 0 pour sa couleur, 1 au plus pâle.
    pub fn paleness(&self, target: Option<Target>) -> f32 {
        let own = target.and_then(|target| self.own.get(&target));
        own.unwrap_or(&self.rest).value(self.now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_scene::theme::{Theme, contrast};

    #[test]
    fn une_valeur_repart_de_la_ou_elle_en_est() {
        let mut fade = Fade::default();
        assert_eq!(fade.next(0.0), None);
        fade.aim(1.0, 10.0, 0.0, LENGTH);
        assert_eq!(fade.value(10.0), 0.0);
        // Vite au début : la moitié du chemin est faite avant la moitié du temps.
        assert!(fade.value(10.0 + LENGTH / 2.0) > 0.8);
        let middle = fade.value(10.03);
        fade.aim(0.0, 10.03, 0.0, LENGTH);
        assert_eq!(fade.value(10.03), middle);
        assert_eq!(fade.value(11.0), 0.0);
        assert_eq!(fade.next(11.0), None);
    }

    #[test]
    fn une_attente_interrompue_ne_se_voit_pas() {
        let mut fade = Fade::default();
        fade.aim(1.0, 1.0, WAIT, LENGTH);
        assert!(fade.next(1.0).is_some_and(|left| (left - WAIT).abs() < 1e-9));
        fade.aim(0.0, 1.05, WAIT, LENGTH);
        assert_eq!(fade.next(1.05), None);
        assert_eq!(fade.value(1.1), 0.0);
    }

    #[test]
    fn chaque_lisere_se_detache_du_plan_dans_les_deux_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            for mark in Mark::ALL {
                let line = theme.color(style(mark).token);
                assert!(
                    contrast(line, theme.color(Token::Plan)) >= 3.0,
                    "{theme:?} {mark:?}"
                );
            }
        }
    }

    #[test]
    fn l_etat_ne_grandit_pas_au_fil_des_survols() {
        let mut session = kyf_app::session::Session::new(kyf_app::samples::generated(50).unwrap());
        session.resize(900.0, 700.0);
        let ids: Vec<_> = session
            .document()
            .devices()
            .iter()
            .map(|device| device.id.clone())
            .collect();
        let mut relief = Relief::default();
        let mut now = 0.0;
        // Ce qui ressort, et ce qui ressortait juste avant : son changement peut n'être pas fini.
        let mut last = [0; 3];
        for id in ids.iter().cycle().take(300) {
            session.reveal(id);
            session.select(None);
            session.hover_at(Some(kyf_scene::Point::new(450.0, 350.0)));
            now += 1.0;
            relief.update(session.plan(), session.focus(), now, false);
            assert!(relief.next().is_some());
            let focus = session.focus();
            let own = [
                focus.devices().count(),
                focus.cables().count(),
                focus.kept().count(),
            ];
            let sizes = [relief.devices.len(), relief.cables.len(), relief.own.len()];
            for ((size, own), last) in sizes.into_iter().zip(own).zip(last) {
                assert!(size <= own + last, "{sizes:?} pour {own} puis {last}");
            }
            last = own;
        }
        session.hover_at(None);
        relief.update(session.plan(), session.focus(), now + 1.0, false);
        relief.now += 1.0;
        assert_eq!(relief.next(), None);
        assert_eq!(relief.paleness(None), 0.0);
        // Le changement suivant oublie tout.
        relief.update(session.plan(), &Arc::new(Focus::default()), now + 3.0, false);
        assert!(relief.devices.is_empty() && relief.cables.is_empty() && relief.own.is_empty());
    }

    /// Supprimer un équipement décale tous les rangs : le relief reste sur les mêmes objets, là où il en était.
    #[test]
    fn un_changement_se_poursuit_sur_le_plan_d_apres() {
        let mut session = kyf_app::session::Session::new(kyf_app::samples::siege().unwrap());
        session.resize(900.0, 700.0);
        let devices = session.document().devices();
        let first = devices[0].id.clone();
        let chosen = devices.last().unwrap().id.clone();
        session.reveal(&chosen);
        let mut relief = Relief::default();
        relief.update(session.plan(), session.focus(), 1.0, false);
        relief.update(session.plan(), session.focus(), 1.03, false);
        let by_id = |relief: &Relief, session: &kyf_app::session::Session| {
            let document = Arc::clone(session.plan().document());
            let name = |rank: &usize| document.devices()[*rank].id.clone();
            let devices = relief.devices.iter();
            let devices: HashMap<_, _> = devices.map(|(rank, fades)| (name(rank), *fades)).collect();
            let name = |rank: &usize| document.links()[*rank].id.clone();
            let cables = relief.cables.iter();
            let cables: HashMap<_, _> = cables.map(|(rank, fade)| (name(rank), *fade)).collect();
            (devices, cables)
        };
        let before = by_id(&relief, &session);
        assert!(before.0.contains_key(&chosen) && !before.1.is_empty());
        let rank = |session: &kyf_app::session::Session| session.plan().document().rank(&chosen).unwrap();
        let old = rank(&session);

        let command = kyf_app::Command::Delete { objects: vec![first] };
        session.play(&command).unwrap().unwrap();
        let plan = session.draft().unwrap().compute();
        assert!(session.receive(plan));
        assert_eq!(rank(&session), old - 1);
        relief.update(session.plan(), session.focus(), 1.03, false);
        assert_eq!(by_id(&relief, &session), before);
        let raised = relief.raised(Some(Target::Device(old - 1))).unwrap();
        assert!(!raised.settled && raised.shares[2] > 0.0 && raised.shares[2] < 1.0);
        assert_eq!(relief.raised(Some(Target::Device(old))), None);
    }
}
