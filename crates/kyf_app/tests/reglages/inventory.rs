//! L'inventaire d'un équipement, de la saisie au fichier, et retour.

use crate::{device, document, id};
use kyf_app::details::{self, CRITICALITIES, Detail, DeviceText, Field, FieldError, STATUSES};
use kyf_app::files;
use kyf_app::session::{Refused, Session};
use kyf_edit::{Command, Refusal};
use kyf_model::ObjectId;
use std::sync::Arc;

const TEXTS: [DeviceText; 13] = [
    DeviceText::Description,
    DeviceText::Vendor,
    DeviceText::Model,
    DeviceText::Serial,
    DeviceText::AssetTag,
    DeviceText::Site,
    DeviceText::Room,
    DeviceText::Rack,
    DeviceText::RackUnit,
    DeviceText::Warranty,
    DeviceText::Gateway,
    DeviceText::Dns,
    DeviceText::Notes,
];

/// Chaque champ qui règle plusieurs objets, laissé vide ou fait d'espaces, ne change rien ; et ce qu'il montre ne compte pas.
#[test]
fn a_plusieurs_un_champ_vide_ne_change_rien() {
    let all: Arc<[ObjectId]> = [id("sw1"), id("sw2")].into();
    let mut fields: Vec<Field> = TEXTS.map(|text| Field::Details(text, Arc::clone(&all))).into();
    fields.extend([
        Field::PortsAccess(Arc::clone(&all)),
        Field::PortsTrunk(Arc::clone(&all)),
    ]);
    for field in &fields {
        for blank in ["", " ", "\u{a0}", "\t \u{202f}"] {
            for shown in ["", "Déjà là"] {
                assert!(field.keeps(shown, blank), "{field:?} {shown:?} {blank:?}");
            }
            assert!(field.erases(blank), "{field:?} {blank:?}");
            // Et si quelqu'un l'écrivait quand même, c'est refusé : seul « Vider pour les 2 » efface.
            if matches!(field, Field::Details(..)) {
                let why = field.command(&id("sw1"), blank).unwrap_err().to_string();
                assert!(why.contains("Vider pour les 2"), "{why}");
            }
        }
        assert!(!field.keeps("", "12"), "{field:?}");
    }
    assert!(Field::PortsTrunk(all).keeps("", " , ;"));
    // Les deux bouts d'un câble diffèrent : son champ est vide, et le reste. Les mêmes, le vider les efface : ils se voient.
    for field in [Field::Untagged, Field::Tagged] {
        assert!(field.keeps("", " ") && !field.keeps("10", ""), "{field:?}");
    }
    // Un seul équipement : vider son champ l'efface.
    assert!(!Field::Detail(DeviceText::Site).keeps("Nantes", ""));
    assert!(Field::Name.keeps("SW", " "));
}

/// Ce qui se tape, ou se colle.
const TYPED: [&str; 9] = [
    "",
    "   ",
    "Cisco",
    "12/03/2029",
    "Ventilateur bruyant.\nRemplacement demandé.",
    "\r\n  retrait\u{202e}\r\nfin \n\n",
    "é👨\u{200d}👩\u{200d}👧 \"\\ <b>",
    "https://exemple.test/fiche?a=1",
    "29/02/2027",
];

/// Un tirage qui se refait : le même à chaque essai.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

fn reopen(session: &Session) -> Session {
    files::open(&session.saving().bytes(None).unwrap())
        .unwrap()
        .session
}

/// Écrire, enregistrer, relire, puis tout annuler : le schéma redevient celui du départ, au signe près.
#[test]
fn ce_qui_est_note_survit_au_fichier_et_s_annule() {
    let names = ["a", "b", "c"];
    for seed in 1..=60 {
        let mut dice = Dice(seed * 0x9e37_79b9);
        let devices = names.map(|name| device(name, Vec::new())).to_vec();
        let mut session = Session::new(document(devices, Vec::new(), Vec::new()));
        let start = session.document().clone();
        let mut steps = 0;
        for _ in 0..12 {
            let one = id(names[dice.roll(names.len())]);
            let some: Vec<ObjectId> = names[dice.roll(3)..].iter().map(|name| id(name)).collect();
            let text = TEXTS[dice.roll(TEXTS.len())];
            let typed = TYPED[dice.roll(TYPED.len())];
            let command = match dice.roll(4) {
                0 => Ok(Command::SetDetail {
                    objects: some,
                    detail: Detail::Status(STATUSES[dice.roll(4)].0),
                }),
                1 => Ok(Command::SetDetail {
                    objects: some,
                    detail: Detail::Criticality(CRITICALITIES[dice.roll(4)].0),
                }),
                2 => Field::Detail(text).command(&one, typed),
                _ => Field::Details(text, Arc::from(some)).command(&one, typed),
            };
            let command = match command {
                Ok(command) => command,
                // Chez plusieurs, rien n'efface : ce que l'on a tapé était vide.
                Err(FieldError::Blank(_)) => {
                    assert!(typed.trim().is_empty(), "{typed:?}");
                    continue;
                }
                Err(_) => {
                    assert_eq!(text, DeviceText::Warranty, "seule une date peut ne pas se lire");
                    continue;
                }
            };
            let before = session.document().clone();
            if session.play(&command).unwrap().is_some() {
                steps += 1;
                assert_ne!(*session.document(), before, "{command:?}");
            }
            // Une seconde fois : la valeur est déjà là, il n'y a pas de pas à annuler.
            assert!(session.play(&command).unwrap().is_none(), "{command:?}");
        }
        assert_eq!(reopen(&session).document(), session.document());
        for _ in 0..steps {
            session.undo().unwrap();
        }
        assert_eq!(*session.document(), start, "{seed}");
    }
}

#[test]
fn ce_qui_se_montre_se_retape_sans_rien_changer() {
    let mut session = Session::new(document(vec![device("a", Vec::new())], vec![], vec![]));
    for text in TEXTS {
        let typed = if text == DeviceText::Warranty {
            "1/2/2030"
        } else {
            TYPED[5]
        };
        let field = Field::Detail(text);
        let command = field.command(&id("a"), typed).unwrap();
        session.play(&command).unwrap();
        let shown = details::text_of(session.document().device(&id("a")).unwrap(), text);
        assert!(!shown.is_empty() && !shown.contains('\u{202e}'), "{text:?}");
        assert_eq!(field.pasted(&shown), shown);
        assert!(
            session
                .play(&field.command(&id("a"), &shown).unwrap())
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn un_texte_trop_long_est_refuse_avec_sa_raison() {
    let mut session = Session::new(document(vec![device("a", Vec::new())], vec![], vec![]));
    for (text, phrase) in [
        (DeviceText::Serial, "300 caractères au plus."),
        (DeviceText::Description, "4\u{202f}000 caractères au plus."),
    ] {
        let field = Field::Detail(text);
        let play = |session: &mut Session, signs| {
            session.play(&field.command(&id("a"), &"é".repeat(signs)).unwrap())
        };
        assert!(play(&mut session, field.most()).unwrap().is_some());
        let refused = play(&mut session, field.most() + 1).unwrap_err();
        assert!(matches!(refused, Refused::Command(Refusal::DetailTooLong { .. })));
        assert_eq!(kyf_app::texts::refused(&refused).to_string(), phrase);
    }
}
