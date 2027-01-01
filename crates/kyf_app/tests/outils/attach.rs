//! Poser et relier d'un seul geste (planche 2F) : le choix d'avant et d'après, « le suivant », et ce qui se dit.

use crate::{Bench, document, id, trio};
use kyf_app::catalog::{self, DeviceKind};
use kyf_app::session::{Refused, Session};
use kyf_app::shortcuts::{Action, Key, Mods};
use kyf_app::texts::Notice;
use kyf_app::tools::{Button, Effect, Offer, landing, offer};
use kyf_model::{Document, Interface, ObjectId, PortMode, PortVlans, VlanId};
use kyf_scene::Point;

fn kind(key: &str) -> &'static DeviceKind {
    catalog::find(key).unwrap()
}

/// Le trio, avec quatre ports libres sur chacun.
fn wired() -> Document {
    let trio = trio();
    let devices = trio.devices().iter().map(|device| {
        let mut device = device.clone();
        let ports = ["1/1", "1/2", "1/3", "1/4"];
        device.interfaces = ports.map(|port| Interface::new(id(port), port)).to_vec();
        device
    });
    document(devices.collect(), trio.links().to_vec())
}

fn start(session: &Session) -> Option<&str> {
    session.start().map(|device| device.id.as_str())
}

/// Pose un équipement déjà relié à celui que propose la ligne. Rend le message.
fn attach(bench: &mut Bench, key: &str, x: f64) -> Notice {
    let from = bench.session.start().unwrap().id.clone();
    let at = Some(Point::new(x, 300.0));
    let effect = bench.tools.attach(kind(key), at, &from, &mut bench.session);
    let Effect::Say(notice) = effect else {
        panic!("{effect:?}")
    };
    notice
}

fn told(session: &Session, key: &str) -> Offer {
    offer(kind(key), session.start().unwrap(), session)
}

#[test]
fn un_seul_ctrl_z_retire_tout_et_rechoisit_le_depart() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    let before = bench.session.document().clone();
    assert_eq!(
        told(&bench.session, "switch"),
        Offer {
            title: "Poser et relier à A".to_owned(),
            detail: "Port 1/1, vers le port 1/1".to_owned(),
            ports: Some(["1/1".to_owned(), "1/1".to_owned()]),
        }
    );
    let notice = attach(&mut bench, "switch", -300.0);
    // L'équipement est choisi, pas son câble.
    let posed = bench.session.selected().unwrap();
    assert_eq!((posed.name.as_str(), posed.position.x), ("SW 1", -300.0));
    assert_eq!(bench.session.document().links().len(), 3);
    assert_eq!(notice.name.as_deref(), Some("SW 1"));
    assert_eq!(notice.to_string(), "SW 1 posé et relié à A, port 1/1.");
    assert_eq!(notice.undoes, Some(bench.session.version()));
    assert_eq!(bench.steps(), 1);

    bench.select("");
    assert!(bench.session.undo().unwrap());
    assert_eq!(*bench.session.document(), before);
    assert_eq!(bench.chosen(), ["a"]);
    assert!(!bench.session.can_undo());
    // Rétablir rend l'équipement et son câble. Le choix ne bouge pas : « / » repart de A.
    assert!(bench.session.redo().unwrap());
    assert_eq!(bench.session.document().links().len(), 3);
    assert_eq!(bench.chosen(), ["a"]);
    assert_eq!(start(&bench.session), Some("a"));
}

/// Ce que l'utilisateur a choisi depuis reste choisi.
#[test]
fn annuler_ne_defait_pas_un_autre_choix() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    attach(&mut bench, "pc", -300.0);
    bench.select("c");
    assert!(bench.session.undo().unwrap());
    assert_eq!(bench.chosen(), ["c"]);
}

/// Un port où d'autres câbles sont peut-être déjà, ou qui a ses VLAN : la ligne le dit avant.
#[test]
fn un_port_partage_ou_deja_regle_se_dit() {
    let vlans = PortVlans {
        mode: PortMode::Access,
        untagged: VlanId::new(77),
        tagged: None,
        voice: None,
    };
    for (shared, vlans, known) in [
        (true, None, " (partagé)"),
        (false, Some(vlans.clone()), " (VLAN déjà réglé)"),
        (true, Some(vlans), " (partagé, VLAN déjà réglé)"),
    ] {
        let trio = trio();
        let mut devices = trio.devices().to_vec();
        devices[0].interfaces = vec![Interface {
            shared,
            vlans,
            ..Interface::new(id("i"), "1/6")
        }];
        let mut bench = Bench::new(document(devices, trio.links().to_vec()), 1.0);
        bench.select("a");
        let detail = told(&bench.session, "switch").detail;
        assert_eq!(detail, format!("Port 1/6{known}, vers le port 1/1"));
    }
}

#[test]
fn le_port_ajoute_se_dit_et_s_en_va_avec_le_reste() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.select("a");
    let before = bench.session.document().clone();
    assert_eq!(told(&bench.session, "pc").detail, "Aucun port : if1 sera ajouté");
    let notice = attach(&mut bench, "pc", -300.0);
    assert_eq!(notice.to_string(), "PC 1 posé et relié à A, port if1 ajouté.");
    let ports = &bench.session.document().device(&id("a")).unwrap().interfaces;
    assert_eq!(ports.len(), 1);
    assert_eq!(
        told(&bench.session, "pc").detail,
        "Plus de port libre : if2 sera ajouté"
    );
    assert!(bench.session.undo().unwrap());
    assert_eq!(*bench.session.document(), before);
    assert_eq!(bench.chosen(), ["a"]);
}

/// Repère 3 : on remplit un switch sans y revenir.
#[test]
fn le_suivant_repart_du_meme_equipement() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    for (rank, port) in ["1/1", "1/2", "1/3"].into_iter().enumerate() {
        let detail = told(&bench.session, "pc").detail;
        assert_eq!(detail, format!("Port {port}, vers le port Ethernet"));
        attach(&mut bench, "pc", -200.0 * (rank + 1) as f64);
        assert_eq!(start(&bench.session), Some("a"));
        assert_eq!(bench.session.selected().unwrap().name, format!("PC {}", rank + 1));
    }
    let ends = bench.session.document().links()[2..].iter();
    assert!(ends.clone().count() == 3 && ends.clone().all(|link| link.a.device == id("a")));
    // Une pose seule ne propose plus que l'équipement posé.
    let effect = bench
        .tools
        .pose(kind("pc"), Some(Point::new(0.0, -300.0)), &mut bench.session);
    assert_eq!(effect, Effect::None);
    assert_eq!(start(&bench.session), start_of_chosen(&bench.session));
}

fn start_of_chosen(session: &Session) -> Option<&str> {
    session.selected().map(|device| device.id.as_str())
}

/// Désigner l'équipement posé, de n'importe quelle façon, fait partir le prochain câble de lui.
#[test]
fn cliquer_sur_l_equipement_pose_repart_de_lui() {
    type Act = fn(&mut Bench, &ObjectId);
    let acts: [(&str, Act); 5] = [
        ("clic", |bench, _| bench.click(-300.0, 300.0)),
        ("clic droit", |bench, _| {
            let at = bench.screen(-300.0, 300.0);
            bench.press_at(at, Button::Secondary);
            bench.release_at(at, Button::Secondary);
        }),
        ("Entrée", |bench, posed| {
            bench
                .session
                .go_to(Some(posed), kyf_app::session::Insets::default());
            assert_eq!(bench.tap(Mods::NONE, Key::Enter), Effect::None);
        }),
        ("ailleurs puis lui", |bench, posed| {
            bench.select("b");
            bench.session.select(Some(posed.clone()));
        }),
        ("tout, puis lui", |bench, posed| {
            bench.act(Action::SelectAll);
            bench.session.select(Some(posed.clone()));
        }),
    ];
    for (name, act) in acts {
        let mut bench = Bench::new(wired(), 1.0);
        bench.select("a");
        attach(&mut bench, "pc", -300.0);
        bench.settle();
        let posed = bench.session.selected().unwrap().id.clone();
        assert_eq!(start(&bench.session), Some("a"), "{name}");
        act(&mut bench, &posed);
        assert_eq!(bench.session.selection(), std::slice::from_ref(&posed), "{name}");
        assert_eq!(start(&bench.session), Some(posed.as_str()), "{name}");
    }
}

/// Le plan qui bouge, un nom qui change : on n'a rien désigné.
#[test]
fn le_reste_n_oublie_pas_le_depart() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    attach(&mut bench, "pc", -300.0);
    bench.settle();
    let at = bench.screen(-500.0, -200.0);
    bench.press_at(at, Button::Middle);
    bench.move_at(Point::new(at.x + 60.0, at.y));
    bench.release_at(Point::new(at.x + 60.0, at.y), Button::Middle);
    let posed = bench.session.selected().unwrap().id.clone();
    let rename = kyf_edit::Command::Rename {
        device: posed,
        name: "Accueil".to_owned(),
    };
    bench.session.play(&rename).unwrap();
    assert_eq!(start(&bench.session), Some("a"));
    // Le départ s'en va : il ne reste que l'équipement choisi.
    let delete = kyf_edit::Command::Delete {
        objects: vec![id("a")],
    };
    bench.session.play(&delete).unwrap();
    assert_eq!(start(&bench.session), start_of_chosen(&bench.session));
    assert!(start(&bench.session).is_some());
}

/// Repère 4 : rien, plusieurs, ou un câble.
#[test]
fn sans_un_seul_equipement_choisi_rien_n_est_propose() {
    let mut bench = Bench::new(wired(), 1.0);
    for chosen in ["", "a b", "ab", "a ab"] {
        bench.select(chosen);
        assert_eq!(start(&bench.session), None, "{chosen}");
    }
}

/// Repère 6.
#[test]
fn un_type_sans_port_dit_pourquoi() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    for (key, title, detail) in [
        ("baie", "Baie ou rack", "Aucun port : se pose sans câble"),
        ("mobile", "", "Sans fil : se pose sans câble"),
    ] {
        let told = told(&bench.session, key);
        assert!(title.is_empty() || told.title == title);
        assert_eq!((told.detail.as_str(), told.ports), (detail, None));
        let effect = bench.tools.attach(kind(key), None, &id("a"), &mut bench.session);
        assert!(matches!(effect, Effect::Failed(_)), "{effect:?}");
    }
    assert!(!bench.session.can_undo());
}

/// Repère 9 : sans pointeur, l'aperçu et la pose tombent au même endroit.
#[test]
fn sans_pointeur_il_tombe_ou_l_apercu_le_montre() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.select("a");
    for _ in 0..3 {
        let told = landing(None, Some(&id("a")), &bench.session);
        let from = id("a");
        bench.tools.attach(kind("pc"), None, &from, &mut bench.session);
        let place = bench.session.selected().unwrap().position;
        assert_eq!((place.x, place.y), (told.x, told.y));
    }
}

#[test]
fn en_lecture_seule_rien_ne_change() {
    let mut bench = Bench::new(wired(), 1.0);
    bench.session.freeze(true);
    bench.select("a");
    let effect = bench.tools.attach(kind("pc"), None, &id("a"), &mut bench.session);
    assert_eq!(effect, Effect::Failed(Refused::ReadOnly));
    assert_eq!(bench.session.document().devices().len(), 3);
    assert_eq!(bench.chosen(), ["a"]);
}
