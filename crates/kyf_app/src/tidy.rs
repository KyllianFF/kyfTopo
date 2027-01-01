//! « Redresser… » et « Ranger par rôle… » : le calcul, l'aperçu et ses mots. Aucune bibliothèque d'interface ici.
//!
//! L'aperçu est un autre schéma, à part : rien n'est écrit dans celui que l'on voit, ni dans son historique, avant « Garder ».

use crate::arrange;
use crate::details::READ_ONLY;
use crate::following::Passing;
use crate::plan::{Draft, Plan, Version};
use crate::session::{Refused, Session};
use crate::texts::{self, Notice, count};
use kyf_edit::{Command, Ids, Transaction};
use kyf_layout::{Hints, tiers};
use kyf_model::{Document, ObjectId, Position};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Une façon de remettre tout un schéma en ordre.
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
/// Ce que ces lignes concernent, sans plusieurs équipements choisis.
const WHOLE: &str = "Tout le schéma";
/// Quand il n'y a rien à ranger.
const EMPTY: &str = "Ajoutez d'abord un équipement.";

/// Ce qui se lit dans le bandeau et pendant le calcul.
pub const NAME: &str = "Aperçu";
/// Montre l'ancien plan, puis revient à l'aperçu.
pub const BEFORE: &str = "Voir avant";
/// Ferme l'aperçu : rien n'a changé.
pub const REFUSE: &str = "Refuser";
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

/// Ce que le menu concerne, avec tant d'équipements choisis. Un seul ne se range pas par rapport à lui-même : c'est alors tout le schéma.
pub fn title(devices: usize) -> String {
    arrange::title(devices).unwrap_or_else(|| WHOLE.to_owned())
}

/// Pourquoi ces deux lignes ne servent pas. `None` : elles servent.
pub fn why(session: &Session) -> Option<&'static str> {
    if !session.changes() {
        Some(READ_ONLY)
    } else if session.document().devices().is_empty() {
        Some(EMPTY)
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

/// Un calcul à faire. Il se suffit à lui-même : un autre fil s'en charge, et le schéma peut changer pendant ce temps.
pub struct Order {
    how: Tidy,
    /// Les seuls qui bougent ; vide : tous.
    chosen: Vec<ObjectId>,
    version: Version,
    document: Arc<Document>,
    memory: Arc<Hints>,
    /// Le VLAN que l'on suit se suit aussi dans l'aperçu : déplacer ne change pas par où il passe.
    following: Option<Arc<Passing>>,
    plan: Arc<Plan>,
}

impl Order {
    /// Remettre en ordre ce qui est choisi, ou tout le schéma.
    ///
    /// # Errors
    /// Un schéma que l'on ne peut que regarder.
    pub fn new(session: &Session, how: Tidy) -> Result<Self, Refused> {
        session.can_change()?;
        let document = session.shared();
        let chosen = session.selection().iter();
        let chosen: Vec<ObjectId> = chosen.filter(|id| document.rank(id).is_some()).cloned().collect();
        let limits = arrange::title(chosen.len()).is_some();
        let draft = session.as_draft();
        Ok(Self {
            how,
            chosen: if limits { chosen } else { Vec::new() },
            version: session.version(),
            document: Arc::clone(document),
            memory: draft.memory,
            following: draft.following,
            plan: Arc::clone(session.plan()),
        })
    }

    /// L'état du schéma dont il part.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Le calcul. `None` : `stop` l'a arrêté.
    ///
    /// # Errors
    /// Un schéma qui ne tiendrait plus dans un fichier. Tout autre refus est un défaut du programme.
    pub fn compute(self, stop: &AtomicBool) -> Result<Option<Preview>, Refused> {
        // Le schéma ouvert n'a qu'une page ; d'un autre, seule la première bougerait.
        let page = self.document.on_page(0);
        let texts = kyf_layout::Texts::of(&page);
        let places = match self.how {
            Tidy::Straighten => tiers::straighten(&page, &self.chosen, stop),
            Tidy::ByRole => tiers::by_role(&page, &texts, &self.chosen, stop),
        };
        let Some(places) = places else {
            return Ok(None);
        };
        let moves = places.iter().filter_map(|(id, to)| {
            Some(Move {
                id: id.clone(),
                from: page.device(id)?.position,
                to: *to,
            })
        });
        let moves: Vec<Move> = moves.collect();
        let chosen: std::collections::HashSet<&ObjectId> = self.chosen.iter().collect();
        let locked = page.devices().iter().filter(|device| device.locked);
        let locked = locked.filter(|device| chosen.is_empty() || chosen.contains(&device.id));
        let locked: Vec<Position> = locked.map(|device| device.position).collect();
        let command = Command::Place { page: None, places };
        // Aucun identifiant ne se tire pour déplacer.
        let Transaction { patch, report } = kyf_edit::plan(&self.document, &command, &mut Ids::seeded(0))?;
        let after = Arc::new(self.document.apply(&patch)?);
        let before = if self.plan.version() == self.version {
            Arc::clone(&self.plan)
        } else {
            let draft = Draft {
                version: self.version,
                document: Arc::clone(&self.document),
                memory: Arc::clone(&self.memory),
                following: self.following.clone(),
            };
            Arc::new(draft.compute())
        };
        let Some(memory) = self.lanes(&after, &moves, stop) else {
            return Ok(None);
        };
        let after = Arc::new(
            Draft {
                version: Version::next(),
                document: after,
                memory,
                following: self.following.clone(),
            }
            .compute(),
        );
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        Ok(Some(Preview {
            how: self.how,
            of: self.version,
            command,
            sides: moves
                .iter()
                .enumerate()
                .map(|(rank, own)| (own.id.clone(), rank))
                .collect(),
            moves,
            locked,
            retraced: report.retraced,
            before,
            after,
        }))
    }

    /// Les routes du schéma remis en ordre : ses câbles prennent les couloirs que le rangement leur a laissés. `None` : `stop` l'a arrêté.
    fn lanes(&self, after: &Arc<Document>, moves: &[Move], stop: &AtomicBool) -> Option<Arc<Hints>> {
        if self.how == Tidy::Straighten || moves.is_empty() {
            return Some(Arc::clone(&self.memory));
        }
        let page = after.on_page(0);
        let moved = moves.iter().map(|own| &own.id).collect();
        let kept: HashMap<&ObjectId, _> = self.memory.routes(&page).collect();
        let before = |id: &ObjectId| kept.get(id).copied();
        let routes = tiers::routes(&page, &kyf_layout::Texts::of(&page), &moved, before, stop)?;
        Some(Arc::new(Hints::from_routes(after, |id| routes.get(id).copied())))
    }
}

/// Le schéma remis en ordre, avant que l'on dise « Garder ».
pub struct Preview {
    how: Tidy,
    of: Version,
    command: Command,
    moves: Vec<Move>,
    /// Le rang de chacun dans `moves`.
    sides: HashMap<ObjectId, usize>,
    locked: Vec<Position>,
    retraced: usize,
    before: Arc<Plan>,
    after: Arc<Plan>,
}

impl Preview {
    /// L'état du schéma qu'il remet en ordre : d'un autre, il ne vaut plus rien.
    pub fn of(&self) -> Version {
        self.of
    }

    /// Ceux qui bougent. Vide : tout est déjà en ordre.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// Ce que fait de celui-ci l'aperçu, s'il le déplace.
    pub fn of_device(&self, id: &ObjectId) -> Option<&Move> {
        self.moves.get(*self.sides.get(id)?)
    }

    /// Où sont les verrouillés qu'il a laissés en place.
    pub fn locked(&self) -> &[Position] {
        &self.locked
    }

    /// De quoi regarder le schéma tel qu'il est, puis tel qu'il serait. Rien ne s'y change.
    pub fn looks(&self) -> [Session; 2] {
        [&self.before, &self.after].map(|plan| {
            let mut session = Session::showing(Arc::clone(plan));
            session.freeze(true);
            session
        })
    }

    /// Ce qui se dit quand rien ne bougerait. `None` : il y a de quoi montrer.
    pub fn nothing(&self) -> Option<Notice> {
        let said = match (self.moves.is_empty(), self.how) {
            (false, _) => return None,
            _ if !self.locked.is_empty() => "Rien d'autre ne peut bouger\u{a0}: le reste est verrouillé.",
            (true, Tidy::Straighten) => "Tout est déjà en ligne.",
            (true, Tidy::ByRole) => "Tout est déjà rangé.",
        };
        Some(texts::plain(said.to_owned()))
    }

    /// Le bandeau : son début en gras, puis la suite. `is_before` : on regarde l'ancien plan.
    pub fn said(&self, is_before: bool) -> (&'static str, String) {
        if is_before {
            return ("Avant.", "Rien n'est changé.".to_owned());
        }
        let done = match self.how {
            Tidy::Straighten => "redressé",
            Tidy::ByRole => "déplacé",
        };
        let moved = self.moves.len();
        let mut said = match moved {
            1 => format!("1 équipement {done}"),
            _ => format!("{} équipements {done}s", count(moved)),
        };
        match self.locked.len() {
            0 => {}
            1 => said.push_str(", 1 verrouillé reste en place"),
            locked => said.push_str(&format!(", {} verrouillés restent en place", count(locked))),
        }
        said.push('.');
        match self.retraced {
            0 => {}
            1 => said.push_str(" 1 câble plié à la main sera retracé."),
            cables => said.push_str(&format!(
                " {} câbles pliés à la main seront retracés.",
                count(cables)
            )),
        }
        ("Aperçu.", said)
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
        if session.version() != self.of {
            return Ok(None);
        }
        if session.play(&self.command)?.is_none() {
            return Ok(None);
        }
        session.show_at_once(&self.after);
        Ok(Some(Notice {
            name: None,
            text: "Schéma réorganisé.".to_owned(),
            undoes: Some(session.version()),
            removes: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Device, Link, Medium};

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
        assert_eq!(title(2), "Les 2 équipements choisis");
        for alone in [0, 1] {
            assert_eq!(title(alone), "Tout le schéma");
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
