//! Plusieurs emplacements, dont un qui ne répond plus ; et les copies qu'un disque ne sait pas chiffrer.

use crate::faux_disque::FakeDress;
use crate::monde::{A, B, World, bytes, ms, s, small};
use kyf_app::file_texts::{self, Button};
use kyf_app::files::{Lock, State};
use kyf_app::tabs::{Choice, Notice, Question};
use kyf_model::{Area, Device, Document, Extent, Note, NoteKind, ObjectId, Position, Relation, RelationKind};
use kyf_storage::Disk;
use std::path::Path;

const FAR: &str = "/partage/loin.kyftopo";
pub const KEY: &str = "/usb/cle.kyftopo";

/// Un schéma ouvert sur le partage, qui se tait ensuite.
fn far() -> World {
    let mut world = World::new();
    world.disk.put(FAR, &bytes(small(1)));
    world.open(FAR);
    world.mute(FAR, true);
    world
}

#[test]
fn un_partage_muet_ne_retient_que_ses_fichiers() {
    let mut world = far();
    world.disk.put(A, &bytes(small(2)));
    let far = world.shown();
    world.edit(20.0);
    world.pass(s(3));
    world.open(A);
    world.edit(20.0);
    world.pass(s(3));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(A).unwrap(), world.document());
    let tab = world.tabs.get(far).unwrap();
    assert_ne!(tab.state(world.now), State::Saved);
    assert!(tab.keeping().has_copy());
    world.mute(FAR, false);
    world.pass(s(3));
    let tab = world.tabs.get(far).unwrap();
    assert_eq!(tab.state(world.now), State::Saved);
    assert_eq!(world.read(FAR).unwrap(), *tab.session().document());
    assert!(world.local("reprise").is_empty());
}

#[test]
fn enregistrer_ailleurs_part_tout_de_suite() {
    let mut world = far();
    let work = world.shown();
    world.edit(20.0);
    world.pass(s(20));
    assert_eq!(world.state(), State::Writing);
    world.tabs.save_as(work, Path::new(A), world.now);
    world.pass(ms(100));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.tabs.shown().unwrap().name(), "a");
    assert_eq!(world.read(A).unwrap(), world.document());
    world.edit(20.0);
    world.pass(s(4));
    assert_eq!(
        (world.state(), world.read(A).unwrap()),
        (State::Saved, world.document())
    );
    // Le partage revient : sa réponse en retard ne change rien, et son fichier peut s'ouvrir dans un autre onglet.
    let now = world.document();
    world.mute(FAR, false);
    world.pass(s(5));
    assert_eq!((world.document(), world.state()), (now, State::Saved));
    let other = world.open(FAR);
    assert!(other != work && world.tabs.all().len() == 2);
    assert!(world.local("reprise").is_empty());
    assert!(world.said().is_empty());
}

/// Un premier choix qui ne répond pas non plus : le suivant prend sa place, et le premier ne revient pas voler l'onglet.
#[test]
fn un_autre_choix_remplace_celui_qui_ne_repond_pas() {
    let mut world = far();
    let work = world.shown();
    world.edit(20.0);
    world.mute(KEY, true);
    world.tabs.save_as(work, Path::new(KEY), world.now);
    world.pass(s(3));
    assert_eq!(world.state(), State::Writing);
    world.tabs.save_as(work, Path::new(A), world.now);
    world.pass(ms(100));
    assert_eq!(
        (world.state(), world.tabs.shown().unwrap().name()),
        (State::Saved, "a".into())
    );
    world.edit(20.0);
    world.mute(KEY, false);
    world.mute(FAR, false);
    world.pass(s(5));
    assert_eq!(world.tabs.shown().unwrap().name(), "a");
    assert_eq!(world.read(A).unwrap(), world.document());
}

/// Un schéma d'une version plus récente se copie à l'octet, sans retourner à son partage muet.
#[test]
fn un_schema_plus_recent_se_copie_sans_son_partage() {
    let mut world = World::new();
    let newer = newer(&bytes(small(1)));
    world.disk.put(FAR, &newer);
    let work = world.open(FAR);
    assert_eq!(world.state(), State::ReadOnly(Lock::Newer));
    world.mute(FAR, true);
    world.tabs.save_as(work, Path::new(A), world.now);
    world.pass(ms(100));
    assert_eq!(world.disk.content(A).unwrap(), newer);
    assert_eq!(world.state(), State::ReadOnly(Lock::Newer));
    assert_eq!(world.tabs.shown().unwrap().name(), "a");
}

/// Un schéma de plusieurs pages s'enregistre comme un autre : ce qui change sur l'une laisse les autres, et tout se rouvre.
#[test]
fn un_schema_de_plusieurs_pages_s_enregistre_en_entier() {
    let pages = include_bytes!("../../../../testdata/format/format-1-pages.kyftopo");
    let mut world = World::new();
    world.disk.put(FAR, pages);
    let work = world.open(FAR);
    assert_eq!(world.state(), State::Saved);
    world.edit(20.0);
    world.tabs.save(work, world.now);
    world.pass(ms(1_000));
    assert_eq!(world.state(), State::Saved);
    let saved = kyf_format::read(&world.disk.content(FAR).unwrap())
        .unwrap()
        .document;
    let before = kyf_format::read(pages).unwrap().document;
    assert_eq!(saved, world.document());
    assert_eq!(saved.pages(), before.pages());
    assert!(saved != before);
}

/// Des zones, des notes et des relations se gardent, et le schéma se modifie.
#[test]
fn des_zones_et_une_relation_se_gardent() {
    let device = |name: &str| Device::new(ObjectId::new(name), "switch", name, Position::default());
    let size = Extent {
        width: 50.0,
        height: 50.0,
    };
    let area = Area::new(ObjectId::new("z"), Position::default(), size);
    let note = Note::new(
        ObjectId::new("n"),
        NoteKind::Info,
        "À garder",
        Position::default(),
    );
    let drawn = Document::new("", vec![device("a"), device("b")], vec![])
        .and_then(|document| document.with_areas(vec![area]))
        .and_then(|document| document.with_notes(vec![note]))
        .unwrap();
    let (a, b) = (ObjectId::new("a"), ObjectId::new("b"));
    let relation = Relation::new(ObjectId::new("r"), RelationKind::Hosting, a, b);
    let related = drawn.clone().with_relations(vec![relation]).unwrap();
    for document in [drawn, related] {
        let mut world = World::new();
        world.disk.put(FAR, &bytes(document.clone()));
        let work = world.open(FAR);
        assert_eq!(
            (world.state(), world.document()),
            (State::Saved, document.clone())
        );
        let clock = file_texts::Clock {
            now: file_texts::Moment::default(),
            local: &|_| file_texts::Moment::default(),
        };
        let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock);
        assert_eq!(banner, None);
        world.edit(20.0);
        world.tabs.save(work, world.now);
        world.pass(ms(1_000));
        let saved = world.read(FAR).unwrap();
        assert!(saved == world.document() && saved != document);
        assert_eq!(saved.areas(), document.areas());
        assert_eq!(saved.relations(), document.relations());
    }
}

/// Plus récent, il se regarde seulement, et toutes ses pages se voient.
#[test]
fn un_schema_plus_recent_montre_toutes_ses_pages() {
    let pages = newer(include_bytes!(
        "../../../../testdata/format/format-1-pages.kyftopo"
    ));
    let mut world = World::new();
    world.disk.put(FAR, &pages);
    world.open(FAR);
    assert_eq!(world.state(), State::ReadOnly(Lock::Newer));
    let clock = file_texts::Clock {
        now: file_texts::Moment::default(),
        local: &|_| file_texts::Moment::default(),
    };
    let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock).unwrap();
    assert!(banner.text.contains("version plus récente"), "{}", banner.text);
    let session = world.tabs.session_mut().unwrap();
    assert!(session.go_to_page(2));
    assert!(
        session
            .sheet()
            .devices()
            .iter()
            .any(|device| device.name == "SALLE")
    );
}

/// Ce fichier, comme l'écrirait une version plus récente : le numéro de son format change, et sa somme de contrôle avec lui.
pub(crate) fn newer(bytes: &[u8]) -> Vec<u8> {
    let crc = |content: &[u8]| {
        !content.iter().fold(!0_u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
            })
        })
    };
    let find = |all: &[u8], part: &[u8]| all.windows(part.len()).position(|one| one == part).unwrap();
    let mut bytes = bytes.to_vec();
    let name = find(&bytes, b"manifest.json");
    let start = name + b"manifest.json".len();
    let size = u32::from_le_bytes(bytes[name - 8..name - 4].try_into().unwrap()) as usize;
    let before = crc(&bytes[start..start + size]).to_le_bytes();
    let number = start + find(&bytes[start..start + size], b"\"format\":1") + 9;
    bytes[number] = b'2';
    let after = crc(&bytes[start..start + size]).to_le_bytes();
    while let Some(at) = bytes.windows(4).position(|one| one == before) {
        bytes[at..at + 4].copy_from_slice(&after);
    }
    bytes
}

/// Quitter avec un partage muet : deux secondes, pas plus, et le travail est proposé au lancement suivant.
#[test]
fn quitter_avec_un_partage_muet_garde_le_brouillon() {
    let mut world = far();
    world.edit(20.0);
    let work = world.document();
    world.pass(ms(500));
    let start = world.now;
    world.tabs.quit(world.now);
    while !world.tabs.is_ready_to_quit(world.now) {
        world.pass(ms(50));
        assert!(world.now - start < s(3), "la fermeture attend trop");
    }
    assert_eq!(world.local("reprise").len(), 1);
    let disk = world.disk.clone();
    drop(world);
    let mut next = World::on(disk);
    next.tabs.seek_leftovers();
    next.pass(ms(100));
    let left = &next.tabs.leftovers()[0];
    assert_eq!(*left.session.document(), work);
    assert!(left.note.path.is_some());
}

/// Un nom déjà pris pendant qu'un travail repris cherche encore son fichier : la recherche continue.
#[test]
fn une_demande_refusee_rend_la_recherche() {
    let mut world = far();
    world.edit(20.0);
    world.pass(s(3));
    let disk = world.disk.clone();
    drop(world);
    let mut world = World::on(disk);
    world.disk.put("/schemas/a.kyftopo", b"pris");
    world.mute(FAR, true);
    world.tabs.seek_leftovers();
    world.pass(ms(100));
    let id = world.tabs.leftovers()[0].id;
    let work = world.tabs.take(id, false, world.now).unwrap();
    world.pass(s(1));
    // Sans extension : kyfTopo pose la question lui-même.
    world.tabs.save_as(work, Path::new("/schemas/a"), world.now);
    world.pass(s(1));
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Replace(work, A.into()))
    );
    world.tabs.keep_other();
    world.mute(FAR, false);
    world.pass(s(5));
    assert_eq!(world.state(), State::Saved);
    assert_eq!(world.read(FAR).unwrap(), world.document());
    assert_eq!(world.disk.content(A).unwrap(), b"pris");
}

/// Un même fichier par deux chemins, donc par deux fils : un seul onglet l'a, même si le premier emplacement ne répond plus.
#[test]
fn deux_chemins_d_un_fichier_menent_au_meme_onglet() {
    let mut world = World::new();
    world.disk.put(FAR, &bytes(small(1)));
    world.disk.second_name(FAR, KEY);
    let work = world.open(FAR);
    world.mute(FAR, true);
    assert_eq!(world.open(KEY), work);
    assert_eq!(world.tabs.all().len(), 1);
    assert_eq!(world.said(), [Notice::AlreadyOpen("loin".into())]);
    // Pas davantage par « Enregistrer sous ».
    world.disk.put(A, &bytes(small(2)));
    let other = world.open(A);
    world.tabs.save_as(other, Path::new(KEY), world.now);
    world.pass(s(1));
    assert_eq!(world.said(), [Notice::TakenBy("loin".into())]);
    assert_eq!(world.tabs.get(other).unwrap().name(), "a");
}

#[test]
fn enregistrer_sous_son_propre_nom_enregistre() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let work = world.open(A);
    world.edit(20.0);
    world.tabs.save_as(work, Path::new(A), world.now);
    world.pass(ms(200));
    assert_eq!(
        (world.state(), world.read(A).unwrap()),
        (State::Saved, world.document())
    );
    assert_eq!(world.said(), [Notice::Saved("a".into())]);
}

/// Un schéma que Windows chiffre, sur un poste dont la clé et le partage ne chiffrent pas.
pub fn secret(folder: &str) -> World {
    let mut world = World::new();
    world.disk.never_encrypts(folder);
    world.disk.put(A, &bytes(small(1)));
    let dress = FakeDress {
        encrypted: true,
        ..FakeDress::default()
    };
    world.disk.set_dress(A, dress);
    world.open(A);
    world
}

#[test]
fn une_copie_en_clair_se_demande_avant_d_ecrire() {
    let mut world = secret("/usb");
    let work = world.shown();
    world.edit(20.0);
    world.pass(s(3));
    world.tabs.save_as(work, Path::new(KEY), world.now);
    world.pass(ms(200));
    let question = Some(Question::Unprotected(work, KEY.into()));
    assert_eq!(world.tabs.question(world.now), question);
    assert!(world.disk.list(Path::new("/usb")).unwrap().is_empty());
    let asked = file_texts::unprotected(world.tabs.shown().unwrap());
    assert_eq!(asked.title, "La copie ne sera pas protégée");
    assert!(asked.buttons.contains(&Button::InClear) && asked.keyboard != Button::InClear);
    // Non : rien n'est écrit, et il garde son fichier.
    world.tabs.refuse_in_clear();
    world.pass(s(1));
    assert_eq!(world.tabs.question(world.now), None);
    assert!(world.disk.content(KEY).is_none());
    assert_eq!(world.tabs.shown().unwrap().name(), "a");
    // Oui.
    world.tabs.save_as(work, Path::new(KEY), world.now);
    world.pass(ms(200));
    world.tabs.accept_in_clear(world.now);
    world.pass(ms(200));
    assert_eq!(
        (world.state(), world.tabs.shown().unwrap().name()),
        (State::Saved, "cle".into())
    );
    assert_eq!(world.read(KEY).unwrap(), world.document());
    assert!(!world.disk.dress(KEY).encrypted);
    assert!(world.said().is_empty(), "il a dit oui : rien à redire");
}

/// Le nom est pris aussi : la protection d'abord, le remplacement ensuite, et le premier oui reste dit.
#[test]
fn la_protection_se_demande_avant_le_remplacement() {
    let mut world = secret("/usb");
    let work = world.shown();
    world.disk.put(KEY, b"pris");
    world.tabs.save_as(work, Path::new("/usb/cle"), world.now);
    world.pass(ms(200));
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Unprotected(work, KEY.into()))
    );
    world.tabs.accept_in_clear(world.now);
    world.pass(ms(200));
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Replace(work, KEY.into()))
    );
    assert_eq!(world.disk.content(KEY).unwrap(), b"pris");
    world.tabs.replace(world.now);
    world.pass(ms(200));
    assert_eq!(world.tabs.question(world.now), None);
    assert_eq!(world.read(KEY).unwrap(), world.document());
}

/// Même Windows ayant posé sa question : elle ne parlait pas de protection.
#[test]
fn remplacer_un_fichier_en_clair_par_un_secret_se_demande() {
    let mut world = secret("/usb");
    let work = world.shown();
    world.disk.put(B, &bytes(small(2)));
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(ms(200));
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Unprotected(work, B.into()))
    );
    assert_eq!(world.read(B).unwrap(), small(2));
}

#[test]
fn la_mienne_a_cote_se_demande_aussi() {
    let mut world = secret("/usb");
    let work = world.shown();
    world.edit(20.0);
    assert!(world.disk.other_writes(A, &bytes(small(7))));
    world.pass(s(4));
    world.disk.never_encrypts("/schemas");
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    world.tabs.choose(work, Choice::Beside, world.now);
    world.pass(ms(200));
    let beside = "/schemas/a (2).kyftopo";
    assert_eq!(
        world.tabs.question(world.now),
        Some(Question::Unprotected(work, beside.into()))
    );
    assert!(world.disk.content(beside).is_none());
    // Non : le conflit attend toujours.
    world.tabs.refuse_in_clear();
    assert_eq!(world.tabs.question(world.now), Some(Question::Conflict(work)));
    world.tabs.choose(work, Choice::Beside, world.now);
    world.pass(ms(200));
    world.tabs.accept_in_clear(world.now);
    world.pass(ms(200));
    assert_eq!(world.read(beside).unwrap(), world.document());
    assert_eq!(world.read(A).unwrap(), small(7));
}

/// Windows refuse, et l'utilisateur insiste : le réglage à regarder se dit alors, pas avant.
#[test]
fn un_refus_redit_apres_reessayer_nomme_le_reglage() {
    let mut world = World::new();
    world.disk.put(A, &bytes(small(1)));
    let work = world.open(A);
    world.weather.borrow_mut().files = Some(5);
    world.edit(20.0);
    world.pass(s(10));
    assert!(world.said().is_empty());
    let clock = file_texts::Clock {
        now: file_texts::Moment::default(),
        local: &|_| file_texts::Moment::default(),
    };
    let banner = file_texts::banner(world.tabs.shown().unwrap(), world.now, clock).unwrap();
    assert!(
        banner
            .text
            .starts_with("Windows protège peut-être ce dossier. Votre travail continue")
    );
    world.tabs.retry(work, world.now);
    world.pass(s(5));
    assert_eq!(world.said(), [Notice::Blocked("a".into())]);
    world.pass(s(60));
    assert!(world.said().is_empty(), "une fois par demande");
    world.tabs.save_as(work, Path::new(B), world.now);
    world.pass(s(5));
    assert_eq!(world.said(), [Notice::Blocked("a".into())]);
}
