//! La liste des récents et ses aperçus : ce qui s'y range, ce qui s'en va, et ce qui n'est jamais lu.

use crate::ailleurs::{KEY, secret};
use crate::faux_disque::{Breakdown, FakeDisk};
use crate::fils::Folder;
use crate::monde::{A, B, FOLDER, SHARE, World, bytes, ms, s, small};
use kyf_app::file_texts::Moment;
use kyf_app::files::{Demand, Disks, RecentId, Seen, ShelfDesk, ShelfJob, ShelfReply, Whereabouts};
use kyf_app::model::Document;
use kyf_app::session::Session;
use kyf_app::tabs::{Event, Preview};
use kyf_storage::{Disk, Secrecy, SystemDisk};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

const LIST: &str = "/local/recents/recents.json";
const FAR: &str = "/partage/loin.kyftopo";

fn id(path: &str) -> RecentId {
    RecentId::of(Path::new(path))
}

/// L'accueil se montre.
fn home(world: &mut World) {
    world.tabs.seek_recents();
    world.pass(ms(100));
    assert!(world.tabs.recents().is_known());
}

fn paths(world: &World) -> Vec<&str> {
    let lines = world.tabs.recents().all().iter();
    lines.map(|line| line.path.to_str().unwrap()).collect()
}

fn place(world: &World, path: &str) -> Whereabouts {
    world.tabs.recents().get(id(path)).unwrap().whereabouts
}

/// 22 h 30 et 23 h 30 à Greenwich, il y a dix jours : deux jours à Paris, donc deux versions à garder.
#[test]
fn les_jours_des_versions_sont_ceux_du_poste() {
    let paris = |time: Duration| Moment::utc(time + s(3_600));
    for (local, expected) in [(None, 51), (Some(paris as fn(Duration) -> Moment), 52)] {
        let mut world = World::new();
        world.disk.tick(Duration::from_secs(20_000 * 86_400));
        let now = world.disk.now().as_secs();
        let old = (now / 86_400 - 10) * 86_400 + 22 * 3_600 + 1_800;
        let folder = "/local/versions/0123456789abcdef";
        world.disk.make_folder(Path::new(folder)).unwrap();
        for taken in [old, old + 3_600].into_iter().chain(now - 50..now) {
            let name = format!("{folder}/{taken:012}-working-0123456789abcdef.kyftopo");
            world.disk.put(&name, b"une version");
        }
        if let Some(local) = local {
            world.tabs.set_local(local);
        }
        home(&mut world);
        assert_eq!(world.local("versions").len(), expected);
    }
}

/// Le dernier dessin, demandé au survol.
fn drawing(world: &mut World, path: &str) -> Option<Document> {
    world.tabs.seek_preview(id(path));
    world.pass(ms(100));
    match world.tabs.recents().preview(id(path)) {
        Preview::Known(drawing) => Some(drawing.session.document().clone()),
        Preview::Absent => None,
        Preview::Waiting => panic!("l'aperçu ne vient pas"),
    }
}

fn drawings(world: &World) -> usize {
    world.local("recents").len()
}

/// Ces fichiers, ouverts dans cet ordre, puis tout fermé et un nouveau lancement.
fn after(all: &[&str]) -> World {
    let mut world = World::new();
    for (path, number) in all.iter().zip(1..) {
        world.disk.put(path, &bytes(small(number)));
        world.open(path);
        world.pass(s(5));
    }
    World::on(world.disk.clone())
}

/// Les opérations du disque sur ces chemins, depuis la remise à zéro.
fn touched(world: &World, under: &str) -> usize {
    let trace = world.disk.trace();
    trace.iter().filter(|(_, path)| path.starts_with(under)).count()
}

/// Critère 47.
#[test]
fn un_partage_n_est_touche_qu_au_clic() {
    let mut world = after(&[A, FAR]);
    world.disk.restart();
    home(&mut world);
    assert_eq!(paths(&world), [FAR, A]);
    assert_eq!(place(&world, FAR), Whereabouts::Shared);
    assert_eq!(touched(&world, SHARE), 0);
    // Le survol ne lit ni l'un ni l'autre des fichiers.
    world.disk.restart();
    assert_eq!(drawing(&mut world, FAR), Some(small(2)));
    assert_eq!(drawing(&mut world, A), Some(small(1)));
    world.pass(s(60));
    assert_eq!((touched(&world, SHARE), touched(&world, FOLDER)), (0, 0));
    world.tabs.open_recent(id(FAR));
    world.pass(s(1));
    assert!(touched(&world, SHARE) > 0);
    assert_eq!(world.document(), small(2));
}

/// Critère 48.
#[test]
fn retirer_de_la_liste_emporte_l_apercu_pas_le_fichier() {
    let mut world = after(&[A, B]);
    home(&mut world);
    assert_eq!(drawings(&world), 2);
    world.tabs.hide_recent(id(A));
    // Une autre lecture ne la ramène pas, et « Annuler » la rend entière.
    home(&mut world);
    assert_eq!((paths(&world), drawings(&world)), (vec![B], 2));
    world.tabs.unhide_recent(id(A));
    world.tabs.forget_recent(id(A));
    home(&mut world);
    assert_eq!((paths(&world), drawings(&world)), (vec![B, A], 2));
    world.tabs.hide_recent(id(A));
    world.tabs.forget_recent(id(A));
    world.pass(ms(100));
    assert_eq!(drawings(&world), 1);
    assert!(
        !String::from_utf8(world.disk.content(LIST).unwrap())
            .unwrap()
            .contains("a.kyftopo")
    );
    assert_eq!(world.read(A), Some(small(1)));
    // Sans attendre que le message parte, la fermeture suffit.
    world.tabs.hide_recent(id(B));
    world.tabs.quit(world.now);
    world.pass(s(1));
    assert_eq!(drawings(&world), 0);
    let mut next = World::on(world.disk.clone());
    home(&mut next);
    assert!(paths(&next).is_empty() && next.read(B).is_some());
}

#[test]
fn les_epingles_d_abord_puis_trente_au_plus() {
    let mut world = World::new();
    let all: Vec<String> = (0..36)
        .map(|number| format!("/schemas/n{number}.kyftopo"))
        .collect();
    for (path, number) in all.iter().zip(1..) {
        world.disk.put(path, &bytes(small(number)));
        let work = world.open(path);
        world.pass(s(1));
        if number <= 3 {
            home(&mut world);
            world.tabs.pin_recent(id(path), true);
        }
        world.tabs.close(work, world.now);
        world.pass(s(1));
    }
    home(&mut world);
    let newest = all[6..].iter().rev();
    let expected: Vec<&String> = all[..3].iter().rev().chain(newest).collect();
    assert_eq!(paths(&world), expected);
    // Ceux qui sont sortis de la liste n'ont plus d'aperçu.
    assert_eq!(drawings(&world), 33);
    // L'ordre se voit tout de suite, et le disque dit pareil.
    world.tabs.pin_recent(id(&all[20]), true);
    assert_eq!(paths(&world)[0], all[20]);
    world.tabs.pin_recent(id(&all[2]), false);
    let shown: Vec<String> = paths(&world).into_iter().map(str::to_owned).collect();
    world.pass(s(1));
    assert_eq!(paths(&world), shown[..shown.len()]);
    // Le nom et le dossier se cherchent, sans les majuscules.
    let found = |text: &str| world.tabs.recents().search(text).len();
    assert_eq!((found(" N20 "), found("SCHEMAS"), found("rien")), (1, 33, 0));
}

#[test]
fn l_apercu_suit_chaque_enregistrement() {
    let mut world = after(&[A]);
    home(&mut world);
    assert_eq!(drawing(&mut world, A), Some(small(1)));
    world.open(A);
    world.edit(40.0);
    world.pass(s(10));
    let saved = world.read(A).unwrap();
    assert_ne!(saved, small(1));
    assert_eq!(drawing(&mut world, A), Some(saved));
    let line = world.tabs.recents().get(id(A)).unwrap();
    assert_eq!(line.devices, Some(small(1).devices().len()));
    assert!(line.modified.is_some());
    // Un enregistrement de plus n'enlève pas l'épingle.
    world.tabs.pin_recent(id(A), true);
    world.edit(40.0);
    world.pass(s(10));
    home(&mut world);
    assert!(world.tabs.recents().get(id(A)).unwrap().is_pinned);
}

#[test]
fn un_schema_protege_ne_laisse_ni_apercu_ni_nombre() {
    let mut world = secret("/usb");
    world.edit(20.0);
    world.pass(s(10));
    let path = world.tabs.shown().unwrap().keeping().path().unwrap().to_owned();
    home(&mut world);
    let line = world.tabs.recents().all().first().unwrap();
    assert_eq!((&line.path, line.devices, line.is_protected), (&path, None, true));
    assert_eq!(drawings(&world), 0);
    assert!(
        String::from_utf8(world.disk.content(LIST).unwrap())
            .unwrap()
            .contains("\"devices\":null")
    );
    assert_eq!(drawing(&mut world, path.to_str().unwrap()), None);
}

/// Il avait un aperçu ; Windows le protège depuis.
#[test]
fn une_protection_venue_apres_retire_l_apercu() {
    let mut world = after(&[A]);
    assert_eq!(drawings(&world), 1);
    let dress = crate::faux_disque::FakeDress {
        encrypted: true,
        ..Default::default()
    };
    world.disk.set_dress(A, dress);
    world.open(A);
    world.pass(s(1));
    assert_eq!(drawings(&world), 0);
}

#[test]
fn une_liste_abimee_ne_gene_pas_et_se_refait() {
    let mut world = after(&[A, B]);
    let good = String::from_utf8(world.disk.content(LIST).unwrap()).unwrap();
    // Une ligne abîmée, une vide, un chemin sans racine : seules les bonnes restent.
    let torn = good.replacen(
        '[',
        r#"[{"path":3},{},{"path":"sans-racine.kyftopo","seen":9},7,"#,
        1,
    );
    world.disk.put(LIST, torn.as_bytes());
    home(&mut world);
    assert_eq!(paths(&world), [B, A]);
    for bad in [&good[..good.len() / 2], "", "[]", "\0\0\0"] {
        world.disk.put(LIST, bad.as_bytes());
        home(&mut world);
        assert!(paths(&world).is_empty(), "{bad}");
    }
    world.open(A);
    world.pass(s(1));
    home(&mut world);
    assert_eq!(paths(&world), [A]);
}

/// Une liste qui ne se lit pas maintenant n'est pas une liste vide : elle ne se remplace pas.
#[test]
fn une_liste_tenue_ne_se_perd_pas() {
    let mut world = after(&[A]);
    let before = world.disk.content(LIST).unwrap();
    world.disk.put(B, &bytes(small(2)));
    world.disk.hold(LIST, true);
    world.open(B);
    world.pass(s(5));
    world.disk.hold(LIST, false);
    assert_eq!(world.disk.content(LIST).unwrap(), before);
    home(&mut world);
    assert_eq!(paths(&world), [A]);
}

/// Un clic sans fichier se dit sur la ligne, sans question ; revenir à l'accueil n'en sait de nouveau plus rien.
#[test]
fn un_clic_sans_fichier_se_dit_sur_sa_ligne() {
    let mut world = after(&[A, FAR]);
    home(&mut world);
    let click = |world: &mut World, path: &str| {
        world.tabs.open_recent(id(path));
        world.pass(s(5));
        let told = std::mem::take(&mut world.events);
        assert!(!told.iter().any(|event| matches!(event, Event::NotOpened(..))));
        assert!(world.tabs.all().is_empty());
        place(world, path)
    };
    world.weather.borrow_mut().away = true;
    let is_sure = |world: &World, path: &str| world.tabs.recents().is_surely_missing(id(path));
    assert_eq!(click(&mut world, A), Whereabouts::Silent);
    assert!(!is_sure(&world, A) && !is_sure(&world, FAR));
    world.weather.borrow_mut().away = false;
    world.disk.other_removes(FAR);
    assert_eq!(click(&mut world, FAR), Whereabouts::Missing(false));
    assert!(is_sure(&world, FAR), "le partage a répondu, sans lui");
    // Une autre lecture, sans quitter l'accueil : la ligne le dit encore.
    world.tabs.pin_recent(id(A), true);
    world.pass(s(1));
    assert_eq!(place(&world, FAR), Whereabouts::Missing(false));
    assert!(is_sure(&world, FAR));
    home(&mut world);
    assert_eq!(place(&world, FAR), Whereabouts::Shared);
    assert!(!is_sure(&world, FAR));
    // Sur un disque de ce poste, cela se voit sans clic, et l'aperçu reste.
    world.disk.other_removes(A);
    home(&mut world);
    assert_eq!(place(&world, A), Whereabouts::Missing(false));
    assert!(is_sure(&world, A));
    assert_eq!(drawing(&mut world, A), Some(small(1)));
    // Un fichier abîmé, lui, se dit comme partout.
    world.disk.put(A, b"rien");
    world.tabs.open_recent(id(A));
    world.pass(s(1));
    assert!(
        world
            .events
            .iter()
            .any(|event| matches!(event, Event::NotOpened(..)))
    );
}

#[test]
fn chercher_le_fichier_deplace_garde_l_epingle() {
    let mut world = after(&[A]);
    home(&mut world);
    world.tabs.pin_recent(id(A), true);
    world.disk.other_removes(A);
    // Le choix ne s'ouvre pas : la ligne ne perd rien.
    world.disk.put(B, b"rien");
    world.tabs.find_recent(id(A), B.into());
    world.pass(s(1));
    home(&mut world);
    assert_eq!(paths(&world), [A]);
    world.disk.put(B, &bytes(small(1)));
    world.tabs.find_recent(id(A), B.into());
    world.pass(s(1));
    home(&mut world);
    assert_eq!(paths(&world), [B]);
    assert!(world.tabs.recents().all()[0].is_pinned);
    assert_eq!(drawings(&world), 1);
}

/// Le fichier cherché est déjà ouvert dans un onglet : la ligne le suit aussi.
#[test]
fn chercher_un_fichier_deja_ouvert_le_suit() {
    let mut world = after(&[A, B]);
    world.open(B);
    world.pass(s(1));
    home(&mut world);
    world.tabs.pin_recent(id(A), true);
    world.disk.other_removes(A);
    world.tabs.find_recent(id(A), B.into());
    world.pass(s(1));
    home(&mut world);
    assert_eq!((paths(&world), world.tabs.all().len()), (vec![B], 1));
    assert!(world.tabs.recents().all()[0].is_pinned);
}

/// Sur un disque plein, « Retirer de la liste » emporte quand même l'aperçu, et la ligne revient : elle est toujours là.
#[test]
fn un_disque_plein_ne_cache_pas_l_echec() {
    let mut world = after(&[A]);
    home(&mut world);
    world.disk.break_down(None);
    world.weather.borrow_mut().local = Some(112);
    world.tabs.hide_recent(id(A));
    world.tabs.forget_recent(id(A));
    world.pass(s(1));
    assert_eq!((paths(&world), drawings(&world)), (vec![A], 0));
}

fn seen(path: PathBuf, number: u32) -> ShelfJob {
    ShelfJob::Seen(Box::new(Seen {
        path,
        modified: None,
        secrecy: Secrecy::Ordinary,
        saving: Session::new(small(number)).saving(),
    }))
}

fn count<D: Disk>(desk: &mut ShelfDesk<D>) -> usize {
    match desk.run(ShelfJob::Recents) {
        Some(ShelfReply::Recents(lines)) => lines.len(),
        _ => panic!("pas de liste"),
    }
}

/// Une coupure à chaque opération : la liste d'avant ou celle d'après, jamais une liste perdue, ni un aperçu d'un schéma retiré.
#[test]
fn une_panne_ne_perd_jamais_la_liste() {
    let desk = |disk: &FakeDisk| {
        ShelfDesk::new(
            disk.clone(),
            "/local/recents".into(),
            "/local/versions".into(),
            "/local/reglages".into(),
        )
    };
    let start = || {
        let disk = FakeDisk::default();
        disk.make_folder(Path::new(FOLDER)).unwrap();
        for (path, number) in [(A, 1), (B, 2)] {
            disk.put(path, b"");
            desk(&disk).run(seen(path.into(), number));
        }
        disk.restart();
        disk
    };
    for job in 0..2 {
        let make = || match job {
            0 => seen(FAR.into(), 3),
            _ => ShelfJob::Forget(id(A)),
        };
        let disk = start();
        desk(&disk).run(make());
        let operations = disk.operations();
        assert!(operations > 5);
        for at in 0..operations {
            let disk = start();
            disk.break_down(Some(Breakdown {
                at,
                code: 112,
                lasts: true,
                done_anyway: false,
            }));
            desk(&disk).run(make());
            disk.break_down(None);
            let found = count(&mut desk(&disk));
            assert!(found == 2 || found == [3, 1][job], "{job} {at}: {found}");
        }
    }
}

/// Ce qui se retire à la dernière seconde part avec le reste, sur les vrais fils.
#[test]
fn la_fermeture_attend_la_liste() {
    let folder = Folder::new();
    let path = folder.at("a.kyftopo");
    let (wake, woken) = channel();
    let disks = Disks::with(SystemDisk, SystemDisk, folder.folders(), move || {
        let _ = wake.send(());
    })
    .unwrap();
    disks.send(Demand::Shelf(seen(path.clone(), 1)));
    // Une réponse arrivée, que personne n'a lue.
    disks.send(Demand::Shelf(ShelfJob::Recents));
    woken.recv_timeout(Duration::from_secs(300)).unwrap();
    let forget = Demand::Shelf(ShelfJob::Forget(RecentId::of(&path)));
    let mut last = Some(forget);
    assert!(disks.finish(Duration::from_secs(300), |_| last.take().into_iter().collect()));
    let mut desk = ShelfDesk::new(
        SystemDisk,
        folder.folders().recents,
        folder.folders().versions,
        folder.folders().settings,
    );
    assert!(last.is_none());
    assert_eq!(count(&mut desk), 0);
}

/// Deux fenêtres écrivent la même liste en même temps, sur le vrai disque : aucune ligne ne se perd.
#[test]
fn deux_fenetres_partagent_la_liste() {
    let folder = Folder::new();
    let folders = folder.folders();
    let desk = || {
        ShelfDesk::new(
            SystemDisk,
            folders.recents.clone(),
            folders.versions.clone(),
            folders.settings.clone(),
        )
    };
    std::thread::scope(|scope| {
        for window in 0..3 {
            let (mut desk, folder) = (desk(), &folder);
            scope.spawn(move || {
                for number in 0..10 {
                    desk.run(seen(folder.at(&format!("f{window}n{number}.kyftopo")), number));
                }
            });
        }
    });
    assert_eq!(count(&mut desk()), 30);
}

/// Une liste abîmée se garde sous un autre nom avant qu'une neuve prenne sa place. Si ce n'est pas possible, rien ne s'écrit.
#[test]
fn une_liste_abimee_se_garde_de_cote() {
    let mut world = after(&[A]);
    let good = world.disk.content(LIST).unwrap();
    let torn = good[..good.len() - 3].to_vec();
    world.disk.put(LIST, &torn);
    // La lire ne change rien.
    home(&mut world);
    assert_eq!(world.disk.content(LIST).unwrap(), torn);
    let copies = |world: &World| -> Vec<Vec<u8>> {
        let names = world.disk.names();
        let names = names.iter().filter(|path| path.contains("recents-abime-"));
        names.map(|path| world.disk.content(path).unwrap()).collect()
    };
    assert!(copies(&world).is_empty());
    world.disk.put(B, &bytes(small(2)));
    world.open(B);
    world.pass(s(2));
    assert_eq!(copies(&world), [torn]);
    home(&mut world);
    assert_eq!(paths(&world), [B]);
    // Une seule copie : la liste neuve est bonne.
    world.tabs.pin_recent(id(B), true);
    world.pass(s(1));
    assert_eq!(copies(&world).len(), 1);
}

/// Les listes abîmées contiennent des chemins : seules les trois dernières se gardent.
#[test]
fn les_listes_abimees_ne_s_accumulent_pas() {
    let mut world = after(&[A]);
    for turn in 0..6_u8 {
        world.disk.put(LIST, &[b'{', turn]);
        let path = B.replace(".kyftopo", &format!("{turn}.kyftopo"));
        world.disk.put(&path, &bytes(small(2)));
        world.open(&path);
        world.pass(s(2));
    }
    let names = world.disk.names();
    let names = names.iter().filter(|path| path.contains("recents-abime-"));
    let mut left: Vec<u8> = names.map(|path| world.disk.content(path).unwrap()[1]).collect();
    left.sort_unstable();
    assert_eq!(left, [3, 4, 5]);
}

/// Une version plus récente en dit plus : ses mots restent, et ses lignes que l'on ne comprend pas aussi.
#[test]
fn une_liste_plus_recente_garde_ses_mots() {
    let mut world = after(&[A]);
    let good = String::from_utf8(world.disk.content(LIST).unwrap()).unwrap();
    let odd = r#"{"path":{"disque":3},"seen":1}"#;
    let newer = good.replacen('{', r#"{"format":2,"dossiers":["x"],"#, 1);
    let newer = newer.replacen("[{", &format!(r#"[{odd},{{"couleur":"rouge","#), 1);
    assert_eq!(newer.matches("couleur").count(), 1);
    world.disk.put(LIST, newer.as_bytes());
    world.disk.put(B, &bytes(small(2)));
    world.open(B);
    world.pass(s(2));
    home(&mut world);
    world.tabs.pin_recent(id(A), true);
    world.pass(s(1));
    let now = String::from_utf8(world.disk.content(LIST).unwrap()).unwrap();
    for word in [
        r#""format":2"#,
        r#""dossiers":["x"]"#,
        r#""couleur":"rouge""#,
        r#""disque":3"#,
    ] {
        assert!(now.contains(word), "{word} : {now}");
    }
    home(&mut world);
    assert_eq!(paths(&world), [A, B]);
}

/// Plusieurs lignes retirées : chacune se rend, ou s'oublie, sans les autres.
#[test]
fn plusieurs_lignes_retirees_se_rendent() {
    let mut world = after(&[A, B, FAR]);
    home(&mut world);
    let before: Vec<String> = paths(&world).into_iter().map(str::to_owned).collect();
    for path in [A, B] {
        world.tabs.hide_recent(id(path));
    }
    world.pass(s(1));
    home(&mut world);
    assert_eq!((paths(&world), drawings(&world)), (vec![FAR], 3));
    for path in [A, B] {
        world.tabs.unhide_recent(id(path));
    }
    assert_eq!(paths(&world), before);
    for path in [A, B] {
        world.tabs.hide_recent(id(path));
    }
    world.tabs.forget_recent(id(A));
    world.tabs.unhide_recent(id(B));
    world.pass(s(1));
    home(&mut world);
    assert_eq!(paths(&world), [FAR, B]);
}

/// Une clé débranchée, ou une autre branchée à sa place : la ligne le dit, mais rien ne prouve que le fichier n'existe plus.
#[test]
fn sur_une_cle_l_absence_n_est_jamais_sure() {
    for folder_is_there in [true, false] {
        let mut world = after(&[KEY]);
        home(&mut world);
        world.disk.other_removes(KEY);
        if !folder_is_there {
            world.disk.break_down(Some(Breakdown {
                at: world.disk.operations(),
                code: 3,
                lasts: true,
                done_anyway: false,
            }));
        }
        world.tabs.open_recent(id(KEY));
        world.pass(s(5));
        world.disk.break_down(None);
        assert_eq!(place(&world, KEY), Whereabouts::Missing(!folder_is_there));
        assert!(!world.tabs.recents().is_surely_missing(id(KEY)));
        world.tabs.pin_recent(id(KEY), true);
        world.pass(s(1));
        assert!(!world.tabs.recents().is_surely_missing(id(KEY)));
    }
}
