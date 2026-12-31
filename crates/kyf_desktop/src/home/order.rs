//! L'ordre des lignes de l'accueil. Tant que l'on peut viser l'une d'elles, aucune ne change de place : un clic déjà parti tomberait sur sa
//! voisine.

use super::Key;

/// Une ligne, dans l'ordre où la liste la donne.
pub struct One<'a> {
    pub key: Key,
    pub name: &'a str,
    /// Le travail gardé qu'elle porte : il avait peut-être sa propre ligne.
    pub draft: Option<Key>,
    /// Vrai si elle est parmi les schémas sans fichier, dont seuls les premiers se montrent.
    pub is_alone: bool,
    /// Faux si la recherche l'écarte, ou si l'on vient de la retirer.
    pub is_seen: bool,
}

/// Ce qui prend une place dans la liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    /// La ligne de ce rang, dans l'ordre donné.
    Row(usize),
    /// Combien de schémas sans fichier ne se montrent pas.
    More(usize),
    /// Celle-ci n'est plus dans la liste. Sa place reste, et ne fait rien.
    Gone(String),
}

struct Rank {
    key: Key,
    name: String,
    /// Derrière « Montrer les autres ».
    is_behind: bool,
    /// Elle se voyait à l'image d'avant.
    was_seen: bool,
    is_gone: bool,
}

/// L'ordre des lignes, d'une image à l'autre.
#[derive(Default)]
pub struct Order(Vec<Rank>);

impl Order {
    /// Rend ce qui se montre. `is_held` : rien ne bouge ; une ligne neuve va en bas, et la place d'une ligne partie reste. `most` : combien
    /// de schémas sans fichier se montrent d'abord. `hidden` : les lignes que l'on vient de retirer soi-même, qui s'en vont tout de suite.
    pub fn turn(&mut self, all: &[One<'_>], is_held: bool, most: Option<usize>, hidden: &[Key]) -> Vec<Slot> {
        if !is_held {
            self.0.clear();
        }
        let is_held = !self.0.is_empty();
        let find = |key: Key| all.iter().position(|one| one.key == key);
        // La liste vient d'apprendre qu'un travail gardé a un fichier : c'est la même ligne.
        for at in 0..self.0.len() {
            let key = self.0[at].key;
            let file = all.iter().find(|one| one.draft == Some(key));
            if let Some(file) = file.filter(|_| find(key).is_none())
                && self.0.iter().all(|rank| rank.key != file.key)
            {
                self.0[at].key = file.key;
            }
        }
        self.0.retain_mut(|rank| {
            rank.is_gone = find(rank.key).is_none() && !hidden.contains(&rank.key);
            !rank.is_gone || rank.was_seen
        });
        let has_more = self.0.iter().any(|rank| rank.is_behind);
        let mut alone = 0;
        for one in all {
            if self.0.iter().any(|rank| rank.key == one.key) {
                continue;
            }
            alone += usize::from(one.is_alone && one.is_seen);
            let is_late = if is_held {
                has_more
            } else {
                most.is_some_and(|most| alone > most)
            };
            self.0.push(Rank {
                key: one.key,
                name: one.name.to_owned(),
                is_behind: one.is_alone && is_late,
                was_seen: false,
                is_gone: false,
            });
        }
        let mut slots = Vec::with_capacity(self.0.len());
        let mut behind = None;
        for rank in &mut self.0 {
            let at = find(rank.key).filter(|at| all[*at].is_seen);
            rank.is_behind &= most.is_some();
            if rank.is_behind {
                // La place de ce bouton reste, même si le dernier vient de partir.
                let place = *behind.get_or_insert_with(|| {
                    slots.push(Slot::More(0));
                    slots.len() - 1
                });
                if let (Slot::More(count), true) = (&mut slots[place], at.is_some()) {
                    *count += 1;
                }
                rank.was_seen = true;
                continue;
            }
            rank.was_seen = at.is_some() || rank.is_gone;
            match at {
                Some(at) => slots.push(Slot::Row(at)),
                None if rank.is_gone => slots.push(Slot::Gone(rank.name.clone())),
                None => {}
            }
        }
        if !is_held {
            slots.retain(|slot| *slot != Slot::More(0));
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::files::RecentId;
    use std::path::Path;

    fn key(number: u64) -> Key {
        Key::File(RecentId::of(Path::new(&number.to_string())))
    }

    fn one(number: u64, name: &str) -> One<'_> {
        One {
            key: key(number),
            name,
            draft: None,
            is_alone: number >= 100,
            is_seen: true,
        }
    }

    /// Ce que la liste montre : le numéro d'une ligne, « autres », ou le nom de celle qui est partie.
    fn shown(slots: &[Slot], all: &[One<'_>]) -> Vec<String> {
        let say = |slot: &Slot| match slot {
            Slot::Row(at) => all[*at].name.to_owned(),
            Slot::More(count) => format!("+{count}"),
            Slot::Gone(name) => format!("({name})"),
        };
        slots.iter().map(say).collect()
    }

    /// Des listes au hasard, l'une après l'autre : tant que rien ne doit bouger, chaque ligne reste au même rang, et chacune y est une
    /// fois. Ensuite, tout est dans l'ordre donné.
    #[test]
    fn rien_ne_bouge_tant_que_l_on_vise() {
        let mut seed = 7_u64;
        let mut random = |below: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % below
        };
        for _ in 0..400 {
            let names: Vec<(u64, String)> = (0..8)
                .chain(100..106)
                .map(|number| (number, format!("n{number}")))
                .collect();
            let mut places = Order::default();
            let mut before: Vec<String> = Vec::new();
            for turn in 0..6 {
                let mut all: Vec<&(u64, String)> = names.iter().filter(|_| random(3) > 0).collect();
                for at in (1..all.len()).rev() {
                    all.swap(at, random(at as u64 + 1) as usize);
                }
                // Les schémas sans fichier d'abord, comme pour de vrai.
                all.sort_by_key(|(number, _)| *number < 100);
                let ones: Vec<One<'_>> = all.iter().map(|(number, name)| one(*number, name)).collect();
                let is_held = turn > 0;
                let slots = places.turn(&ones, is_held, Some(3), &[]);
                let now = shown(&slots, &ones);
                let bare = |text: &String| text.trim_matches(['(', ')']).to_owned();
                for (was, is) in before.iter().zip(&now) {
                    assert!(bare(was) == bare(is) || was.starts_with('+') && is.starts_with('+'));
                }
                assert!(now.len() >= before.len());
                let mut once: Vec<String> = now.iter().map(bare).collect();
                once.sort();
                once.dedup();
                assert_eq!(once.len(), now.len());
                // Aucune ne manque : elle se voit, ou « Montrer les autres » la compte.
                let rows = slots.iter().filter(|slot| matches!(slot, Slot::Row(_))).count();
                let more = slots.iter().find_map(|slot| match slot {
                    Slot::More(count) => Some(*count),
                    _ => None,
                });
                assert_eq!(rows + more.unwrap_or_default(), ones.len());
                before = now;
            }
            let ones: Vec<One<'_>> = names.iter().map(|(number, name)| one(*number, name)).collect();
            let slots = places.turn(&ones, false, None, &[]);
            assert_eq!(slots, (0..ones.len()).map(Slot::Row).collect::<Vec<_>>());
        }
    }

    /// Un travail gardé passe sur la ligne de son fichier quand la liste arrive : il garde sa place.
    #[test]
    fn un_travail_garde_sa_place_avec_son_fichier() {
        let mut places = Order::default();
        let before = [one(100, "Travail"), one(1, "Un")];
        places.turn(&before, false, Some(3), &[]);
        let mut file = one(2, "Deux");
        file.draft = Some(key(100));
        let after = [one(1, "Un"), file];
        let slots = places.turn(&after, true, Some(3), &[]);
        assert_eq!(shown(&slots, &after), ["Deux", "Un"]);
    }

    /// Ce que l'on retire soi-même s'en va tout de suite, revient à sa place, et ne laisse rien une fois oublié.
    #[test]
    fn une_ligne_retiree_revient_a_sa_place() {
        let mut places = Order::default();
        let all = || vec![one(1, "Un"), one(2, "Deux"), one(3, "Trois")];
        let without = || vec![one(1, "Un"), one(3, "Trois")];
        places.turn(&all(), false, Some(3), &[]);
        let slots = places.turn(&without(), true, Some(3), &[key(2)]);
        assert_eq!(shown(&slots, &without()), ["Un", "Trois"]);
        let slots = places.turn(&all(), true, Some(3), &[]);
        assert_eq!(shown(&slots, &all()), ["Un", "Deux", "Trois"]);
        places.turn(&without(), true, Some(3), &[key(2)]);
        let slots = places.turn(&without(), true, Some(3), &[]);
        assert_eq!(shown(&slots, &without()), ["Un", "Trois"]);
    }
}
