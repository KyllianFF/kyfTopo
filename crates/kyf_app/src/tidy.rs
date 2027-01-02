//! « Redresser… » et « Ranger par rôle… » : le calcul, l'aperçu et ses mots. Aucune bibliothèque d'interface ici.
//!
//! L'aperçu est un autre schéma, à part : rien n'est écrit dans celui que l'on voit, ni dans son historique, avant « Garder ».

use crate::arrange;
use crate::details::READ_ONLY;
use crate::plan::{Plan, Version};
use crate::session::{Refused, Session};
use crate::texts::{self, Notice, count};
use kyf_edit::Command;
use kyf_model::{CableShape, Document, ObjectId, Position};
use kyf_scene::sign::Mark;
use std::collections::HashMap;
use std::sync::Arc;

mod order;

pub use order::{Order, Wish};

/// Une façon de remettre toute une page en ordre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tidy {
    /// Mettre en ligne ce qui l'est presque.
    Straighten,
    /// Un étage par rôle, d'Internet aux postes.
    ByRole,
}

/// Les lignes du menu : leur nom, et ce qu'elles font.
pub const LINES: [(Tidy, &str, &str); 2] = [
    (
        Tidy::Straighten,
        "Redresser…",
        "Met en ligne ce qui l'est presque",
    ),
    (
        Tidy::ByRole,
        "Ranger par rôle…",
        "Internet en haut, les postes en bas",
    ),
];
/// Ce que ces lignes concernent, sans plusieurs équipements choisis : avec une seule page, puis avec plusieurs.
const WHOLE: [&str; 2] = ["Tout le schéma", "Toute cette page"];
/// Quand il n'y a rien à ranger.
const EMPTY: &str = "Ajoutez d'abord un équipement.";
/// Quand il n'y a pas de quoi ranger dans les zones choisies.
const BARE: &str = "Ces zones n'ont pas deux équipements à ranger.";

/// Ce qui se lit dans le bandeau et pendant le calcul.
pub const NAME: &str = "Aperçu";
/// Montre l'ancien plan, puis revient à l'aperçu.
pub const BEFORE: &str = "Voir avant";
/// Ferme l'aperçu : rien n'a changé.
pub const REFUSE: &str = "Refuser";
/// Passe aux câbles à angle, quand d'autres passeraient sur des icônes.
pub const ANGLED: &str = "Passer aux câbles à angle";
/// Écrit les nouvelles places.
pub const KEEP: &str = "Garder";
/// Ce qui ferme l'aperçu et ce qui le garde, au clavier.
pub const KEYS: [&str; 2] = ["Échap", "Entrée"];
/// Pourquoi « Garder » est grisé pendant que l'on regarde l'ancien plan.
pub const KEEP_LATER: &str = "Revenez d'abord à l'aperçu.";
/// Pourquoi les autres commandes sont grisées.
pub const BUSY: &str = "Gardez ou refusez d'abord l'aperçu.";
/// Un long calcul.
pub const WAIT: &str = "Rangement en cours…";
/// L'arrête.
pub const STOP: &str = "Arrêter";

/// Ce que le menu concerne, avec tant d'équipements choisis, ou de zones. Un seul ne se range pas par rapport à lui-même : c'est alors
/// toute la page.
pub fn title(session: &Session, devices: usize) -> String {
    let whole = WHOLE[usize::from(session.document().page_count() > 1)];
    let are_areas = arrange::moves_areas(session, session.selection());
    arrange::title(devices, are_areas).unwrap_or_else(|| whole.to_owned())
}

/// Les équipements à ranger : ceux qui sont choisis ou, si ce sont des zones, ceux qu'elles contiennent. `None` : toute la page, comme le
/// dit [`title`].
fn aimed(session: &Session) -> Option<Vec<ObjectId>> {
    let chosen = session.selection();
    let are_areas = arrange::moves_areas(session, chosen);
    arrange::title(arrange::devices(session, chosen), are_areas)?;
    let inside = if are_areas {
        session.inside(chosen)
    } else {
        Vec::new()
    };
    let all = if are_areas { &inside } else { chosen };
    let is_device = |id: &&ObjectId| session.sheet().rank(id).is_some();
    Some(all.iter().filter(is_device).cloned().collect())
}

/// Pourquoi ces deux lignes ne servent pas. `None` : elles servent.
pub fn why(session: &Session) -> Option<&'static str> {
    if !session.changes() {
        Some(READ_ONLY)
    } else if session.sheet().devices().is_empty() {
        Some(EMPTY)
    } else if aimed(session).is_some_and(|aimed| aimed.len() < 2) {
        Some(BARE)
    } else {
        None
    }
}

/// Ce qui se dit quand le calcul s'arrête sur une faute.
pub fn failed() -> Notice {
    texts::plain("Le rangement n'a pas abouti. Rien n'a changé.".to_owned())
}

/// Un équipement que l'aperçu déplace.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    /// L'équipement.
    pub id: ObjectId,
    /// Où il est encore.
    pub from: Position,
    /// Où il irait.
    pub to: Position,
}

/// Un verrouillé que l'aperçu laisse en place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fixed {
    /// Où il est.
    pub at: Position,
    /// Le côté de son dessin, dans l'unité du plan.
    pub side: f64,
    /// Le signe de son statut : rien ne se pose dessus.
    pub mark: Option<Mark>,
}

/// Pourquoi rien ne bougerait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Still {
    /// Tout est en ordre, aux verrouillés près.
    Ordered,
    /// Tous ceux que l'on demandait de ranger sont verrouillés.
    Locked,
    /// Une zone ne pourrait pas suivre : elle est verrouillée, elle couvrirait d'autres équipements ou une autre zone.
    Areas,
    /// Le schéma se lirait moins bien. Ce n'est pas dire qu'il est au mieux : on n'a pas tout essayé.
    Unfound,
    /// De même, mais sans avoir essayé des câbles à angle : d'autres pages changeraient aussi.
    Kept,
}

/// La page remise en ordre, avant que l'on dise « Garder ».
pub struct Preview {
    wish: Wish,
    of: Version,
    command: Command,
    moves: Vec<Move>,
    /// Les notes qui bougent avec eux, et de combien.
    notes: Vec<(ObjectId, Position)>,
    /// Combien de notes suivent un équipement ou une zone, puis combien n'accompagnent personne.
    follow: usize,
    apart: usize,
    /// Le rang de chacun dans `moves`.
    sides: HashMap<ObjectId, usize>,
    locked: Vec<Fixed>,
    /// Combien de zones il a laissées en place, avec ce qu'elles contiennent.
    areas: usize,
    /// Combien de zones verrouillées restent en place pendant que des équipements y bougent.
    fixed: usize,
    /// Combien de câbles, puis de relations, y perdent leurs coudes.
    retraced: [usize; 2],
    /// Combien de câbles y passent sur un équipement qui n'est pas le leur.
    covering: usize,
    /// La nouvelle forme des câbles, s'il la change.
    shape: Option<CableShape>,
    /// Pourquoi rien ne bouge. `None` : il y a de quoi montrer.
    still: Option<Still>,
    /// Le même avec des câbles à angle, si plus aucun ne passe alors sur un équipement.
    angled: Option<Box<Preview>>,
    /// Le rang de la page, puis le schéma entier, tel qu'il est et tel qu'il serait.
    page: usize,
    wholes: [Arc<Document>; 2],
    before: Arc<Plan>,
    after: Arc<Plan>,
}

impl Preview {
    /// Vrai s'il vaut encore : le schéma n'a pas changé depuis, et l'on regarde la page qu'il remet en ordre.
    pub fn holds(&self, session: &Session) -> bool {
        self.of == session.version() && self.wish.is_here(session)
    }

    /// Ce qui a été demandé.
    pub fn wish(&self) -> &Wish {
        &self.wish
    }

    /// Ceux qui bougent. Vide : tout est déjà en ordre.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// Les notes qui bougent avec eux, et de combien.
    pub fn notes(&self) -> &[(ObjectId, Position)] {
        &self.notes
    }

    /// Ce que fait de celui-ci l'aperçu, s'il le déplace.
    pub fn of_device(&self, id: &ObjectId) -> Option<&Move> {
        self.moves.get(*self.sides.get(id)?)
    }

    /// Les verrouillés qu'il a laissés en place.
    pub fn locked(&self) -> &[Fixed] {
        &self.locked
    }

    /// De quoi regarder le schéma tel qu'il est, puis tel qu'il serait. Rien ne s'y change.
    pub fn looks(&self) -> [Session; 2] {
        let [before, after] = &self.wholes;
        [(before, &self.before), (after, &self.after)]
            .map(|(whole, plan)| Session::placed(whole, self.page, Arc::clone(plan)))
    }

    /// Ce qui se dit quand rien ne bougerait. `None` : il y a de quoi montrer.
    pub fn nothing(&self) -> Option<Notice> {
        let said = match (self.still?, self.wish.how) {
            (Still::Unfound, _) => "Rien de mieux trouvé.",
            (Still::Kept, _) => "Rien de mieux trouvé avec cette forme de câbles.",
            (Still::Areas, _) => "Rien n'a bougé\u{a0}: une zone n'aurait pas pu suivre ses équipements.",
            (Still::Locked, _) => "Rien ne peut bouger\u{a0}: tout est verrouillé.",
            (Still::Ordered, Tidy::Straighten) => "Tout est déjà en ligne.",
            (Still::Ordered, Tidy::ByRole) => "Tout est déjà rangé.",
        };
        let mut said = said.to_owned();
        // L'un d'eux peut être hors de sa rangée : on dit pourquoi il y est encore.
        if let (Some(Still::Ordered), Some(stay)) = (self.still, self.stay()) {
            said.push_str(&format!(" {stay}."));
        }
        Some(texts::plain(said))
    }

    /// Les verrouillés, en quelques mots. `None` : il n'y en a pas.
    fn stay(&self) -> Option<String> {
        match self.locked.len() {
            0 => None,
            1 => Some("1 verrouillé reste en place".to_owned()),
            locked => Some(format!("{} verrouillés restent en place", count(locked))),
        }
    }

    /// Le même aperçu avec des câbles à angle. `None` : ils n'y gagnent rien, ou le sont déjà.
    pub fn angled(&self) -> Option<&Preview> {
        self.angled.as_deref()
    }

    /// Passe à celui-ci.
    pub fn into_angled(self) -> Option<Preview> {
        self.angled.map(|angled| *angled)
    }

    /// Le bandeau : son début en gras, puis la suite. `is_before` : on regarde l'ancien plan.
    pub fn said(&self, is_before: bool) -> (&'static str, String) {
        if is_before {
            return ("Avant.", "Rien n'est changé.".to_owned());
        }
        let done = match self.wish.how {
            Tidy::Straighten => "redressé",
            Tidy::ByRole => "déplacé",
        };
        let moved = self.moves.len();
        let mut said = match moved {
            0 if self.still.is_none() => "Les zones s'ajustent autour des noms".to_owned(),
            1 => format!("1 équipement {done}"),
            _ => format!("{} équipements {done}s", count(moved)),
        };
        if let Some(stay) = self.stay() {
            said.push_str(&format!(", {stay}"));
        }
        said.push('.');
        said.push_str(&self.annotated());
        match self.areas {
            0 => {}
            1 => said.push_str(" 1 zone reste en place avec ses équipements."),
            areas => said.push_str(&format!(
                " {} zones restent en place avec leurs équipements.",
                count(areas)
            )),
        }
        match self.fixed {
            0 => {}
            1 => said.push_str(" 1 zone verrouillée ne bouge pas."),
            areas => said.push_str(&format!(" {} zones verrouillées ne bougent pas.", count(areas))),
        }
        if self.shape.is_some() {
            said.push_str(" Les câbles passent à angle.");
        }
        said.push_str(&self.unbent());
        match self.covering {
            0 => {}
            1 => said.push_str(" 1 câble passera sur une icône."),
            cables => said.push_str(&format!(" {} câbles passeront sur des icônes.", count(cables))),
        }
        ("Aperçu.", said)
    }

    /// Ce qui perd ses coudes, en une phrase courte : le bandeau d'une fenêtre étroite n'a que peu de lignes. Vide s'il n'y a rien.
    fn unbent(&self) -> String {
        let cables = |cables| if cables == 1 { "câble" } else { "câbles" };
        let relations = |relations| if relations == 1 { "relation" } else { "relations" };
        match self.retraced {
            [0, 0] => String::new(),
            [1, 0] => " 1 câble plié à la main sera retracé.".to_owned(),
            [own, 0] => format!(" {} câbles pliés à la main seront retracés.", count(own)),
            [0, 1] => " 1 relation pliée sera retracée.".to_owned(),
            [0, own] => format!(" {} relations pliées seront retracées.", count(own)),
            [one, other] => format!(
                " {} {} et {} {} pliés seront retracés.",
                count(one),
                cables(one),
                count(other),
                relations(other)
            ),
        }
    }

    /// « 2 notes suivent, 1 reste à part. » Vide sans note à dire.
    fn annotated(&self) -> String {
        let follow = match self.follow {
            0 => String::new(),
            1 => " 1 note suit".to_owned(),
            notes => format!(" {} notes suivent", count(notes)),
        };
        let apart = match (self.apart, self.follow) {
            (0, 0) => return String::new(),
            (0, _) => String::new(),
            (1, 0) => " 1 note reste à part".to_owned(),
            (notes, 0) => format!(" {} notes restent à part", count(notes)),
            (1, _) => ", 1 reste à part".to_owned(),
            (notes, _) => format!(", {} restent à part", count(notes)),
        };
        format!("{follow}{apart}.")
    }

    /// La même chose au lecteur d'écran, avec les touches.
    pub fn spoken(&self, is_before: bool) -> String {
        let (start, said) = self.said(is_before);
        let keys = if is_before {
            "Échap pour refuser."
        } else {
            "Entrée pour garder, Échap pour refuser."
        };
        format!("{start} {said} {keys}")
    }

    /// Écrit les nouvelles places dans le schéma : un seul pas à annuler, et le même dessin qu'à l'aperçu. Rend ce qui s'en dit ; `None` si
    /// le schéma a changé depuis, et rien n'est écrit.
    ///
    /// # Errors
    /// Un schéma que l'on ne peut que regarder : rien ne change.
    pub fn keep(&self, session: &mut Session) -> Result<Option<Notice>, Refused> {
        if !self.holds(session) {
            return Ok(None);
        }
        if session.play(&self.command)?.is_none() {
            return Ok(None);
        }
        session.show_at_once(&self.after);
        let is_alone = session.document().page_count() < 2;
        let said = if is_alone {
            "Schéma réorganisé."
        } else {
            "Page réorganisée."
        };
        Ok(Some(Notice {
            before: "",
            name: None,
            text: said.to_owned(),
            undoes: Some(session.version()),
            removes: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Device, Document, Link, Medium};
    use std::sync::atomic::AtomicBool;

    /// Une étoile de travers, avec un câble plié à la main.
    fn askew(locked: bool) -> Session {
        let device = |(name, kind, x, y): (&str, &str, f64, f64)| Device {
            locked: locked && name == "PC-2",
            ..Device::new(ObjectId::new(name), kind, name, Position { x, y })
        };
        let devices = [
            ("SW", "switch", 0.0, 0.0),
            ("PC-1", "pc", 300.0, -40.0),
            ("PC-2", "pc", -250.0, 90.0),
            ("RTR", "routeur", 20.0, 300.0),
        ];
        let link = |name: &str, a: &str, b: &str| {
            Link::new(
                ObjectId::new(name),
                ObjectId::new(a),
                ObjectId::new(b),
                Medium::Copper,
            )
        };
        let mut bent = link("1", "SW", "PC-1");
        bent.waypoints = vec![Position { x: 120.0, y: 90.0 }];
        let links = vec![bent, link("2", "SW", "PC-2"), link("3", "RTR", "SW")];
        Session::new(Document::new("Étoile", devices.map(device).to_vec(), links).unwrap())
    }

    fn preview(session: &Session, how: Tidy) -> Preview {
        let order = Order::new(session, how).unwrap();
        order.compute(&AtomicBool::new(false)).unwrap().unwrap()
    }

    #[test]
    fn rien_ne_change_avant_garder_puis_un_seul_pas_rend_tout() {
        let mut session = askew(false);
        let (before, version) = (session.document().clone(), session.version());
        let made = preview(&session, Tidy::ByRole);
        assert_eq!((session.document(), session.version()), (&before, version));
        assert!(!session.can_undo());
        assert_eq!(
            made.said(false).1,
            "4 équipements déplacés. 1 câble plié à la main sera retracé."
        );
        let [old, new] = made.looks();
        assert_eq!(*old.document(), before);
        assert!(!new.changes());
        let y = |name: &str| new.document().device(&ObjectId::new(name)).unwrap().position.y;
        assert!(y("RTR") < y("SW") && y("SW") < y("PC-1"));

        let said = made.keep(&mut session).unwrap().unwrap();
        assert_eq!(said.to_string(), "Schéma réorganisé.");
        assert_eq!(said.undoes, Some(session.version()));
        assert_eq!(session.document(), new.document());
        // Son dessin est déjà là : celui de l'aperçu.
        assert!(session.draft().is_none());
        assert!(Arc::ptr_eq(session.plan(), &made.after));
        assert!(session.undo().unwrap());
        assert_eq!(*session.document(), before);
        assert!(!session.can_undo() && session.redo().unwrap());
        assert_eq!(session.document(), new.document());
    }

    /// Les câbles à angle prennent des couloirs que l'ouverture n'aurait pas choisis : ils y restent après « Garder », après un
    /// aller-retour dans l'historique, et dans le fichier. Annuler rend les anciens.
    #[test]
    fn les_couloirs_se_gardent_s_annulent_et_s_enregistrent() {
        use kyf_model::{CableShape, Cabling};

        let hosts = (0..40).map(|rank| {
            let place = Position {
                x: f64::from(rank % 7) * 90.0,
                y: f64::from(rank / 7) * 90.0,
            };
            Device::new(
                ObjectId::new(format!("p{rank}")),
                "pc",
                format!("POSTE-{rank}"),
                place,
            )
        });
        let switch = Device::new(
            ObjectId::new("sw"),
            "switch",
            "SW-01",
            Position { x: 0.0, y: 900.0 },
        );
        let links = (0..40).map(|rank| {
            let (id, host) = (
                ObjectId::new(format!("c{rank}")),
                ObjectId::new(format!("p{rank}")),
            );
            Link::new(id, ObjectId::new("sw"), host, Medium::Copper)
        });
        let net = Document::new("40 postes", hosts.chain([switch]).collect(), links.collect()).unwrap();
        let mut session = Session::new(net.with_cabling(Cabling {
            shape: CableShape::Angled,
            combed: false,
        }));
        let first = session.plan().scene().clone();
        let settle = |session: &mut Session| {
            if let Some(draft) = session.draft() {
                assert!(session.receive(draft.compute()));
            }
        };

        let made = preview(&session, Tidy::ByRole);
        let shown = made.after.scene().clone();
        // Sans souvenir de ses couloirs, le même schéma se dessine autrement : c'est bien eux que l'on suit.
        assert!(
            *Session::new(made.after.document().as_ref().clone())
                .plan()
                .scene()
                != shown
        );
        made.keep(&mut session).unwrap();
        assert!(*session.plan().scene() == shown);
        let bytes = session.saving().bytes(None).unwrap();
        assert!(*crate::files::open(&bytes).unwrap().session.plan().scene() == shown);
        assert!(session.undo().unwrap());
        settle(&mut session);
        assert!(*session.plan().scene() == first);
        assert!(session.redo().unwrap());
        settle(&mut session);
        assert!(*session.plan().scene() == shown);
        assert!(session.saving().bytes(None).unwrap() == bytes);
    }

    /// Le VLAN suivi l'est aussi dans l'aperçu, et le plan gardé n'est pas à redessiner.
    #[test]
    fn le_vlan_suivi_l_est_aussi_dans_l_apercu() {
        let mut session = Session::new(crate::samples::siege().unwrap());
        let vlan = session.vlans()[0].number;
        session.follow(Some(vlan));
        let draft = session.draft().unwrap();
        assert!(session.receive(draft.compute()));
        let made = preview(&session, Tidy::ByRole);
        for look in made.looks() {
            assert_eq!(look.followed(), Some(vlan));
            assert!(look.draft().is_none());
        }
        made.keep(&mut session).unwrap().unwrap();
        assert_eq!(session.followed(), Some(vlan));
        assert!(session.draft().is_none());
    }

    #[test]
    fn un_apercu_d_un_autre_etat_n_ecrit_rien() {
        let mut session = askew(false);
        let made = preview(&session, Tidy::Straighten);
        session
            .play(&Command::Move {
                objects: vec![ObjectId::new("SW")],
                by: Position { x: 5.0, y: 0.0 },
            })
            .unwrap();
        let before = session.document().clone();
        assert!(made.keep(&mut session).unwrap().is_none());
        assert_eq!(*session.document(), before);
    }

    #[test]
    fn en_lecture_seule_rien_ne_se_calcule_ni_ne_s_ecrit() {
        let mut session = askew(false);
        let made = preview(&session, Tidy::ByRole);
        session.freeze(true);
        assert!(Order::new(&session, Tidy::ByRole).is_err());
        assert_eq!(why(&session), Some(READ_ONLY));
        assert!(made.keep(&mut session).is_err());
        assert!(!session.can_undo());
    }

    #[test]
    fn seuls_les_choisis_bougent_et_le_titre_le_dit() {
        let mut session = askew(false);
        session.select_only([ObjectId::new("SW"), ObjectId::new("PC-1"), ObjectId::new("1")]);
        let made = preview(&session, Tidy::ByRole);
        for own in made.moves() {
            assert!(["SW", "PC-1"].contains(&own.id.as_str()), "{own:?}");
        }
        assert!(made.of_device(&ObjectId::new("RTR")).is_none());
        assert_eq!(title(&session, 2), "Les 2 équipements choisis");
        for alone in [0, 1] {
            assert_eq!(title(&session, alone), "Tout le schéma");
        }
        // Un seul choisi : tout le schéma, comme le titre.
        session.select_only([ObjectId::new("SW")]);
        assert_eq!(preview(&session, Tidy::ByRole).moves().len(), 4);
    }

    #[test]
    fn le_bandeau_compte_ce_qui_bouge_et_ce_qui_reste() {
        let session = askew(true);
        let made = preview(&session, Tidy::ByRole);
        assert_eq!(made.locked().len(), 1);
        assert!(made.of_device(&ObjectId::new("PC-2")).is_none());
        assert_eq!(
            made.spoken(false),
            "Aperçu. 3 équipements déplacés, 1 verrouillé reste en place. 1 câble plié à la main sera retracé. Entrée pour garder, Échap pour refuser."
        );
        assert_eq!(made.said(true), ("Avant.", "Rien n'est changé.".to_owned()));
    }

    /// Un pli de relation perdu se dit comme celui d'un câble, en une seule phrase ; une relation droite ne se dit pas.
    #[test]
    fn le_bandeau_dit_les_relations_retracees() {
        use kyf_model::{Relation, RelationKind};
        let relation = |name: &str, a: &str, b: &str, is_bent: bool| Relation {
            waypoints: is_bent
                .then_some(Position { x: 30.0, y: 160.0 })
                .into_iter()
                .collect(),
            ..Relation::new(
                ObjectId::new(name),
                RelationKind::Dependency,
                ObjectId::new(a),
                ObjectId::new(b),
            )
        };
        let one = vec![
            relation("r1", "RTR", "PC-1", true),
            relation("r2", "PC-1", "PC-2", false),
        ];
        let two = vec![
            relation("r1", "RTR", "PC-1", true),
            relation("r2", "PC-1", "PC-2", true),
        ];
        // « Redresser » ne bouge que le routeur : la seconde relation garde son pli, et ne se compte pas.
        for (how, relations, has_cable, left, said) in [
            (Tidy::ByRole, &one, false, 0, " 1 relation pliée sera retracée."),
            (
                Tidy::ByRole,
                &two,
                false,
                0,
                " 2 relations pliées seront retracées.",
            ),
            (
                Tidy::ByRole,
                &one,
                true,
                0,
                " 1 câble et 1 relation pliés seront retracés.",
            ),
            (
                Tidy::ByRole,
                &two,
                true,
                0,
                " 1 câble et 2 relations pliés seront retracés.",
            ),
            (
                Tidy::Straighten,
                &two,
                true,
                1,
                " 1 relation pliée sera retracée.",
            ),
        ] {
            let base = askew(false).document().clone();
            let mut links = base.links().to_vec();
            if !has_cable {
                links[0].waypoints.clear();
            }
            let document = Document::new("Étoile", base.devices().to_vec(), links).unwrap();
            let document = document.with_relations(relations.clone()).unwrap();
            let mut session = Session::new(document);
            let made = preview(&session, how);
            assert!(
                made.said(false).1.ends_with(said),
                "{how:?} {}",
                made.said(false).1
            );
            made.keep(&mut session).unwrap();
            let kept = session.document().relations().iter();
            assert_eq!(
                kept.filter(|own| !own.waypoints.is_empty()).count(),
                left,
                "{how:?}"
            );
        }
    }

    #[test]
    fn deja_range_rien_ne_se_montre() {
        let mut session = askew(false);
        preview(&session, Tidy::ByRole).keep(&mut session).unwrap();
        for (how, said) in [
            (Tidy::ByRole, "Tout est déjà rangé."),
            (Tidy::Straighten, "Tout est déjà en ligne."),
        ] {
            let made = preview(&session, how);
            assert_eq!(made.nothing().unwrap().to_string(), said, "{:?}", made.moves());
        }
        assert_eq!(why(&Session::new(Document::default())), Some(EMPTY));
    }

    /// Un verrouillé parmi d'autres n'empêche pas les autres de bouger : on ne dit pas que tout l'est.
    #[test]
    fn un_verrouille_parmi_d_autres_ne_fait_pas_dire_que_tout_l_est() {
        let mut session = askew(true);
        preview(&session, Tidy::ByRole).keep(&mut session).unwrap();
        let said = |session: &Session, how| preview(session, how).nothing().unwrap().to_string();
        assert_eq!(
            said(&session, Tidy::ByRole),
            "Tout est déjà rangé. 1 verrouillé reste en place."
        );
        assert_eq!(
            said(&session, Tidy::Straighten),
            "Tout est déjà en ligne. 1 verrouillé reste en place."
        );

        let locking = |names: &[&str]| {
            let whole = session.document();
            let devices = whole.devices().iter().map(|device| Device {
                locked: names.contains(&device.id.as_str()),
                ..device.clone()
            });
            let links = whole.links().to_vec();
            Session::new(Document::new("Étoile", devices.collect(), links).unwrap())
        };
        let all = "Rien ne peut bouger\u{a0}: tout est verrouillé.";
        for how in [Tidy::ByRole, Tidy::Straighten] {
            assert_eq!(said(&locking(&["SW", "PC-1", "PC-2", "RTR"]), how), all);
            // Seuls comptent ceux que l'on demande de ranger.
            let mut some = locking(&["SW", "PC-2"]);
            assert!(said(&some, how).ends_with(" 2 verrouillés restent en place."));
            some.select_only(["SW", "PC-2"].map(ObjectId::new));
            assert_eq!(said(&some, how), all);
        }
    }

    #[test]
    fn arreter_ne_rend_rien() {
        let order = Order::new(&askew(false), Tidy::ByRole).unwrap();
        assert!(order.compute(&AtomicBool::new(true)).unwrap().is_none());
    }

    #[test]
    fn un_autre_fil_peut_s_en_charger() {
        fn sent<T: Send>() {}
        sent::<Order>();
        sent::<Preview>();
    }
}
