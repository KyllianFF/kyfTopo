//! Une seule fenêtre par séance : la place, les messages, et ce qui arrive quand l'une des deux s'arrête.

use crate::faux_disque::{Breakdown, FakeDisk, When};
use kyf_storage::{Disk, MAX_MESSAGE, Post, PostEntry};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const CALLS: &str = "/local/fenetre-1";
const LOCK: &str = "/local/fenetre-1/lock";
const HOLDER: &str = "/local/fenetre-1/processus";
const LIMIT: Duration = Duration::from_secs(5);

fn enter(disk: &FakeDisk, message: &[u8]) -> PostEntry<FakeDisk> {
    Post::enter(disk, Path::new(CALLS), message, LIMIT, |_| {})
}

fn first(disk: &FakeDisk) -> Post<FakeDisk> {
    match enter(disk, b"premier") {
        PostEntry::First(post) => post,
        other => panic!("{other:?}"),
    }
}

fn take(post: &Post<FakeDisk>, disk: &FakeDisk) -> Vec<Vec<u8>> {
    post.take(disk, |bytes| Some(bytes.to_vec()), |_| true)
}

/// Les fichiers du dossier, sans le verrou ni le numéro du programme.
fn files(disk: &FakeDisk) -> Vec<String> {
    let mut names = disk.names();
    names.retain(|name| name.starts_with(CALLS) && ![LOCK, HOLDER].contains(&name.as_str()));
    names
}

#[test]
fn la_premiere_a_la_place_et_recoit_les_suivantes() {
    let disk = FakeDisk::default();
    let post = Rc::new(first(&disk));
    assert!(!post.is_waiting(&disk));
    let got = Rc::new(RefCell::new(Vec::new()));
    let (theirs, found) = (Rc::clone(&post), Rc::clone(&got));
    disk.restart();
    disk.event(When::Wait(3), move |disk| {
        assert!(theirs.is_waiting(disk));
        found.borrow_mut().extend(take(&theirs, disk));
        assert!(!theirs.is_waiting(disk));
        assert!(take(&theirs, disk).is_empty(), "une seule fois");
    });
    assert!(matches!(enter(&disk, b"un schema"), PostEntry::Delivered));
    assert_eq!(*got.borrow(), [b"un schema"]);
    assert!(files(&disk).is_empty());
}

#[test]
fn une_fenetre_qui_ne_repond_pas_ne_retient_que_le_temps_dit() {
    let disk = FakeDisk::default();
    let post = first(&disk);
    let start = disk.now();
    assert!(matches!(enter(&disk, b"un schema"), PostEntry::Alone(None)));
    let time = disk.now() - start;
    assert!(time >= LIMIT && time < LIMIT * 2, "{time:?}");
    // Elle se réveille : le message n'est plus pour elle. Plus tard, le ménage passe.
    assert!(!post.is_waiting(&disk) && take(&post, &disk).is_empty());
    disk.tick(Duration::from_secs(31));
    take(&post, &disk);
    assert!(files(&disk).is_empty());
}

#[test]
fn une_fenetre_morte_laisse_sa_place() {
    let disk = FakeDisk::default();
    drop(first(&disk));
    let post = first(&disk);
    // Elle meurt pendant que l'on attend.
    let held = RefCell::new(Some(post));
    disk.restart();
    disk.event(When::Wait(4), move |_| drop(held.borrow_mut().take()));
    let start = disk.now();
    let PostEntry::First(post) = enter(&disk, b"un schema") else {
        panic!("la place est libre")
    };
    assert!(disk.now() - start < Duration::from_secs(1));
    // Son propre message n'est pas à refaire.
    assert!(take(&post, &disk).is_empty());
}

/// Le suivant rencontre celle qui a la place avant de lui laisser son message : ensuite, il serait trop tard pour lui céder le premier
/// plan. Un numéro absent ou illisible ne gêne rien.
#[test]
fn le_suivant_rencontre_celle_qui_a_la_place() {
    let own = std::process::id().to_string();
    for (number, met) in [
        (Some(own.as_bytes()), Some(std::process::id())),
        (None, None),
        (Some(b"".as_slice()), None),
        (Some(b"-1"), None),
        (Some(b"99999999999"), None),
        (Some(b"\xff"), None),
    ] {
        let disk = FakeDisk::default();
        let post = first(&disk);
        assert_eq!(disk.content(HOLDER).unwrap(), own.as_bytes());
        match number {
            Some(number) => disk.put(HOLDER, number),
            None => disk.other_removes(HOLDER),
        }
        disk.restart();
        disk.event(When::Wait(2), move |disk| {
            assert_eq!(take(&post, disk).len(), 1);
            disk.event(When::Before(usize::MAX), move |_| drop(post));
        });
        let mut found = None;
        let entry = Post::enter(&disk, Path::new(CALLS), b"un schema", LIMIT, |number| {
            assert!(files(&disk).is_empty(), "le message est déjà parti");
            found = Some(number);
        });
        assert!(matches!(entry, PostEntry::Delivered));
        assert_eq!(found, met);
    }
}

/// Le numéro d'une fenêtre morte ne passe pas pour le nôtre, même si le disque refuse d'écrire.
#[test]
fn la_place_prise_porte_toujours_le_bon_numero() {
    let run = |broken: Option<Breakdown>| {
        let disk = FakeDisk::default();
        drop(first(&disk));
        disk.put(HOLDER, b"1");
        disk.restart();
        disk.break_down(broken);
        let entry = enter(&disk, b"un schema");
        (matches!(entry, PostEntry::First(_)), disk)
    };
    let (_, disk) = run(None);
    let own = std::process::id().to_string();
    assert_eq!(disk.content(HOLDER).unwrap(), own.as_bytes());
    for at in 0..disk.trace().len() {
        let broken = Breakdown {
            at,
            code: 5,
            lasts: false,
            done_anyway: false,
        };
        let (is_first, disk) = run(Some(broken));
        let number = disk.content(HOLDER);
        assert!(
            !is_first || number.is_none_or(|number| number == own.as_bytes()),
            "au rang {at}"
        );
    }
}

/// À chaque opération de celle qui attend, l'autre prend ce qu'elle trouve : le message est fait une fois, jamais deux, jamais zéro.
#[test]
fn un_message_est_fait_exactement_une_fois() {
    let count = {
        let disk = FakeDisk::default();
        let _post = first(&disk);
        disk.restart();
        enter(&disk, b"un schema");
        disk.trace().len()
    };
    let (mut here, mut there) = (0, 0);
    for rank in 0..=count {
        let disk = FakeDisk::default();
        let post = first(&disk);
        let got = Rc::new(RefCell::new(0));
        let found = Rc::clone(&got);
        disk.restart();
        disk.event(When::Before(rank), move |disk| {
            *found.borrow_mut() += take(&post, disk).len();
            // Elle reste ouverte jusqu'au bout.
            disk.event(When::Before(usize::MAX), move |_| drop(post));
        });
        let own = match enter(&disk, b"un schema") {
            PostEntry::Delivered => 0,
            PostEntry::First(_) | PostEntry::Alone(_) => 1,
        };
        assert_eq!(own + *got.borrow(), 1, "au rang {rank}");
        here += own;
        there += *got.borrow();
    }
    assert!(here > 0 && there > 0, "{here} et {there}");
}

/// Chaque opération de celle qui envoie échoue à son tour : jamais de demande perdue.
#[test]
fn une_panne_ne_perd_pas_la_demande() {
    let run = |broken: Option<Breakdown>| {
        let disk = FakeDisk::default();
        let post = first(&disk);
        disk.restart();
        disk.break_down(broken);
        let got = Rc::new(RefCell::new(0));
        let found = Rc::clone(&got);
        disk.event(When::Wait(40), move |disk| {
            *found.borrow_mut() += take(&post, disk).len();
            disk.event(When::Before(usize::MAX), move |_| drop(post));
        });
        let entry = enter(&disk, b"un schema");
        let own = usize::from(!matches!(entry, PostEntry::Delivered));
        (own + *got.borrow(), disk.trace().len())
    };
    let (_, count) = run(None);
    for at in 0..count {
        for (code, lasts, done_anyway) in [(5, false, false), (112, true, false), (5, false, true)] {
            let broken = Breakdown {
                at,
                code,
                lasts,
                done_anyway,
            };
            let (done, _) = run(Some(broken));
            assert!(done >= 1, "{broken:?}");
        }
    }
}

#[test]
fn un_dossier_ouvert_a_d_autres_comptes_ne_sert_pas() {
    let disk = FakeDisk::default();
    disk.share(true);
    assert!(matches!(enter(&disk, b"un schema"), PostEntry::Alone(Some(_))));
    disk.share(false);
    let _post = first(&disk);
    disk.share(true);
    assert!(matches!(enter(&disk, b"un schema"), PostEntry::Alone(Some(_))));
    assert!(files(&disk).is_empty(), "rien n'est écrit");
}

#[test]
fn ce_qui_ne_tient_pas_attend_le_releve_suivant() {
    let disk = FakeDisk::default();
    let post = first(&disk);
    for (number, text) in [b"aa", b"bb", b"cc"].into_iter().enumerate() {
        disk.put(&format!("{CALLS}/message-{number:013}.json"), text);
    }
    let some = |mut room: usize| {
        let read = |bytes: &[u8]| Some(bytes.to_vec());
        let fits = |message: &Vec<u8>| {
            let left = room.checked_sub(message.len());
            room = left.unwrap_or(0);
            left.is_some()
        };
        post.take(&disk, read, fits)
    };
    assert_eq!(some(5), [b"aa", b"bb"]);
    assert_eq!(some(5), [b"cc"]);
}

#[test]
fn les_messages_sont_bornes() {
    let disk = FakeDisk::default();
    let post = first(&disk);
    let heavy = vec![b'a'; MAX_MESSAGE + 1];
    assert!(matches!(enter(&disk, &heavy), PostEntry::Alone(Some(_))));
    assert!(files(&disk).is_empty());
    // Trop gros, mal nommé ou incompris : laissé, sans être lu ni pris.
    let message = |number: usize| format!("{CALLS}/message-{number:013}.json");
    disk.put(&message(0), &heavy);
    disk.put(&format!("{CALLS}/autre.json"), b"a");
    disk.restart();
    assert!(take(&post, &disk).is_empty());
    assert!(disk.trace().iter().all(|(act, _)| *act != "read"));
    disk.put(&message(1), b"incompris");
    assert!(post.take(&disk, |_| None::<()>, |()| true).is_empty());
    assert_eq!(files(&disk).len(), 3);
    for number in 2..130 {
        disk.put(&message(number), b"a");
    }
    assert!(matches!(enter(&disk, b"un schema"), PostEntry::Alone(Some(_))));
}
