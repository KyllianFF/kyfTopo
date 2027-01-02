//! Le PDF et le tableau : ce qui se règle, ce que l'on voit, et ce qui se retient. Tous les réseaux sont inventés.

use super::*;
use kyf_app::model::{Device, DeviceDetails, Link, Page};
use kyf_app::samples;

const TITLE_FIELD: &str = "Titre";
const AUTHOR: &str = "Auteur (facultatif)";
const DATE: &str = "Date";
/// Le 1er janvier 2027, à midi.
const TODAY: Duration = Duration::from_secs(1_798_804_800);

/// Le siège, puis des pages de tant d'équipements.
pub(super) fn book(pages: &[(&str, usize)]) -> Document {
    let siege = samples::siege().unwrap();
    let names = ["Vue d'ensemble"]
        .into_iter()
        .chain(pages.iter().map(|(name, _)| *name));
    let names = names.enumerate().map(|(rank, name)| Page {
        id: ObjectId::new(format!("p{rank}")),
        name: name.to_owned(),
    });
    let (mut devices, mut links) = (siege.devices().to_vec(), siege.links().to_vec());
    for (page, (_, count)) in pages.iter().enumerate() {
        let of = |rank: usize| ObjectId::new(format!("p{page}-{rank}"));
        for rank in 0..*count {
            let place = Position {
                x: 190.0 * (rank % 8) as f64,
                y: 170.0 * (rank / 8) as f64,
            };
            let mut own = Device::new(of(rank), "switch", format!("SW-{}-{}", page + 2, rank + 1), place);
            own.address = Some(format!("10.0.{}.{}/24", page + 2, rank + 1));
            own.page = Some(ObjectId::new(format!("p{}", page + 1)));
            devices.push(own);
        }
        for rank in 1..*count {
            let end = |rank: usize| kyf_app::model::End {
                device: of(rank),
                interface: None,
            };
            let medium = kyf_app::model::Medium::MultiModeFiber;
            let mut link = Link::new(
                ObjectId::new(format!("l{page}-{rank}")),
                end(rank - 1),
                end(rank),
                medium,
            );
            link.page = Some(ObjectId::new(format!("p{}", page + 1)));
            links.push(link);
        }
    }
    Document::paged("Réseau du siège", names.collect(), devices, links)
        .unwrap()
        .with_vlans(siege.vlans().to_vec())
        .unwrap()
        .with_cabling(siege.cabling())
        .with_labels(siege.labels())
}

pub(super) const FOUR: [(&str, usize); 3] = [("Salle serveurs", 3), ("Étage 1", 3), ("Étage 2", 6)];

/// Ouvre la fenêtre sur ce schéma, dans ce format.
fn open(builder: HarnessBuilder<App>, pages: &[(&str, usize)], card: &str) -> Bench {
    let mut bench = siege(builder);
    bench.window.state_mut().set_today(TODAY);
    if !pages.is_empty() {
        let path = bench.file("Reseau du siege.kyftopo", book(pages));
        bench.open(&[&path]);
        settle(&mut bench.window);
    }
    begin(&mut bench);
    choose(
        &mut bench,
        card,
        if card == PDF { "PDF" } else { "Tableau (.csv)" },
    );
    bench
}

/// Attend que cette feuille soit dessinée.
#[track_caller]
fn sees(bench: &mut Bench, sheet: &str) {
    let name = format!("Aperçu, feuille {sheet}");
    bench.until(&name, |window| has(window, &name));
    bench.window.run();
}

fn small() -> HarnessBuilder<App> {
    builder(Theme::Light, [1280.0, 800.0], 1.0)
}

#[test]
fn on_feuillette_et_on_choisit_les_pages() {
    let mut bench = open(small(), &FOUR, PDF);
    sees(&mut bench, "1 sur 4");
    press(&mut bench, "Feuille suivante");
    sees(&mut bench, "2 sur 4");
    assert!(shows(&bench.window, "Feuille 2 sur 4"));
    press(&mut bench, "Feuille précédente");
    press(&mut bench, "Feuille précédente");
    sees(&mut bench, "1 sur 4");
    // La liste reste ouverte pendant que l'on coche, et l'aperçu suit.
    bench.window.get_by_label("Pages\u{a0}: Les 4 pages").focus();
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Enter);
    bench.window.run();
    assert_eq!(focused(&bench.window).as_deref(), Some("Les 4 pages"));
    press(&mut bench, "Étage 1, 3 équipements");
    ready(&mut bench);
    sees(&mut bench, "1 sur 3");
    assert!(has(&bench.window, "Pages\u{a0}: 3 pages"));
    press(&mut bench, "Étage 2, 6 équipements");
    press(&mut bench, "Salle serveurs, 3 équipements");
    // La dernière ne se décoche pas.
    let last_one = bench
        .window
        .query_all_by_label_contains("Vue d'ensemble, ")
        .last()
        .unwrap();
    last_one.click_accesskit();
    bench.window.run();
    ready(&mut bench);
    sees(&mut bench, "1 sur 1");
    assert!(has(&bench.window, "Pages\u{a0}: Vue d'ensemble"));
    press(&mut bench, "Les 4 pages");
    ready(&mut bench);
    sees(&mut bench, "1 sur 4");
    // Échap ferme la liste, pas la fenêtre, et rend le clavier au bouton.
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
    assert!(!has(&bench.window, "Étage 1, 3 équipements") && has(&bench.window, TITLE));
    assert_eq!(
        focused(&bench.window).as_deref(),
        Some("Pages\u{a0}: Les 4 pages")
    );
}

/// Toutes les pages sont cochées, et l'aperçu commence par celle que l'on regardait.
#[test]
fn l_apercu_commence_par_la_page_que_l_on_regarde() {
    let mut bench = siege(small());
    bench.window.state_mut().set_today(TODAY);
    let path = bench.file("Reseau du siege.kyftopo", book(&FOUR));
    bench.open(&[&path]);
    assert!(bench.window.state_mut().session_mut().go_to_page(2));
    settle(&mut bench.window);
    begin(&mut bench);
    choose(&mut bench, PDF, "PDF");
    sees(&mut bench, "3 sur 4");
    assert!(has(&bench.window, "Pages\u{a0}: Les 4 pages"));
    // La page que l'on regarde reste celle du schéma, quoi que l'on feuillette.
    press(&mut bench, "Feuille précédente");
    sees(&mut bench, "2 sur 4");
    assert_eq!(bench.window.state().session().page(), 2);
}

/// Le papier, les cases et l'auteur restent pour la fois suivante ; les pages et le titre, non.
#[test]
fn ce_qui_s_imprime_se_retient() {
    let mut bench = open(small(), &FOUR, PDF);
    let value = |bench: &Bench, name: &str| {
        let node = bench.window.get_by_role_and_label(Role::TextInput, name);
        node.accesskit_node().value().unwrap_or_default()
    };
    assert_eq!(value(&bench, TITLE_FIELD), "Reseau du siege");
    assert_eq!(
        (value(&bench, AUTHOR), value(&bench, DATE)),
        (String::new(), "01/01/2027".to_owned())
    );
    // Tab va du titre à l'auteur, et chaque touche ne refait pas tout.
    bench
        .window
        .get_by_role_and_label(Role::TextInput, TITLE_FIELD)
        .focus();
    bench.window.run();
    bench.key(Modifiers::NONE, Key::Tab);
    bench.window.run();
    bench.window.event(Event::Text("Service réseau".to_owned()));
    bench.window.run_steps(2);
    assert!(!is_ready(&bench.window));
    ready(&mut bench);
    assert_eq!(value(&bench, AUTHOR), "Service réseau");
    press(&mut bench, "A3");
    press(&mut bench, "Légende");
    press(&mut bench, "Pages\u{a0}: Les 4 pages");
    press(&mut bench, "Étage 1, 3 équipements");
    bench.key(Modifiers::NONE, Key::Escape);
    ready(&mut bench);
    let to = bench.folder.at("Plan.pdf");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "«\u{a0}Plan.pdf\u{a0}» écrit, 3 feuilles.");
    assert!(std::fs::read(&to).unwrap().starts_with(b"%PDF"));
    begin(&mut bench);
    assert_eq!(value(&bench, AUTHOR), "Service réseau");
    assert!(has(&bench.window, "Pages\u{a0}: Les 4 pages"));
    let is_on = |bench: &Bench, label: &str| {
        let toggled = last(&bench.window, label).accesskit_node().toggled();
        toggled == Some(eframe::egui::accesskit::Toggled::True)
    };
    assert!(is_on(&bench, "A3") && is_on(&bench, "Cartouche") && !is_on(&bench, "Légende"));
    // Sans cartouche, ses champs n'ont plus lieu d'être.
    press(&mut bench, "Cartouche");
    ready(&mut bench);
    assert!(
        bench
            .window
            .query_by_role_and_label(Role::TextInput, AUTHOR)
            .is_none()
    );
}

/// Un avis à la fois. L'aperçu montre la feuille dont il parle, et son bouton y remédie.
#[test]
fn un_avis_montre_sa_feuille_et_son_remede() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let pages = [("Salle serveurs", 3), ("Étage 1", 0)];
        let mut bench = open(builder(Theme::Light, size, 1.0), &pages, PDF);
        sees(&mut bench, "3 sur 3");
        assert!(shows(
            &bench.window,
            "Étage 1 est vide\u{a0}: sa feuille le sera aussi."
        ));
        last(&bench.window, "La retirer").focus();
        bench.window.run();
        bench.key(Modifiers::NONE, Key::Enter);
        bench.window.run();
        ready(&mut bench);
        sees(&mut bench, "2 sur 2");
        assert!(!has(&bench.window, "La retirer"));
        // Le bouton n'est plus là : le clavier est à ce qu'il a changé.
        assert_eq!(focused(&bench.window).as_deref(), Some("Pages\u{a0}: 2 pages"));
    }
    let mut bench = open(small(), &[("Bâtiment A", 160)], PDF);
    sees(&mut bench, "2 sur 2");
    assert!(shows(
        &bench.window,
        "Les noms de Bâtiment A seront illisibles en A4."
    ));
    press(&mut bench, "Passer en A3");
    ready(&mut bench);
    bench.until("plus rien à en dire", |window| !has(window, "Passer en A3"));
    assert_eq!(focused(&bench.window).as_deref(), Some("A3"));
}

/// Ouvre ce fichier comme un autre programme qui ne le prête pas.
#[cfg(windows)]
fn hold_file(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::write(path, b"ancien").unwrap();
    let mut options = std::fs::OpenOptions::new();
    options.read(true).share_mode(0).open(path).unwrap()
}

/// Un lecteur de PDF tient l'ancien fichier : on le dit, et l'on réessaie sans tout recommencer.
#[cfg(windows)]
#[test]
fn un_fichier_ouvert_ailleurs_se_reessaie() {
    for (card, name) in [(PDF, "Plan.pdf"), (CSV, "Plan.csv")] {
        let mut bench = open(small(), &[], card);
        let path = bench.folder.at(name);
        let held = hold_file(&path);
        bench.plan(&[&path]);
        press(&mut bench, CHOOSE);
        let title = format!("«\u{a0}{name}\u{a0}» est ouvert dans un autre programme");
        bench.until("le refus", |window| has(window, &title));
        bench.reads();
        assert_eq!(focused(&bench.window).as_deref(), Some("Réessayer"));
        assert!(has(&bench.window, "Autre nom…"));
        drop(held);
        assert_eq!(std::fs::read(&path).unwrap(), b"ancien");
        bench.key(Modifiers::NONE, Key::Enter);
        done(&mut bench, name);
        assert!(std::fs::read(&path).unwrap().len() > 400);
    }
}

/// Le siège, avec des numéros de série et d'inventaire.
pub(in crate::files) fn inventory() -> Document {
    let siege = samples::siege().unwrap();
    let mut devices = siege.devices().to_vec();
    for (rank, own) in devices.iter_mut().take(3).enumerate() {
        own.details = Some(Arc::new(DeviceDetails {
            serial: format!("ESSAI-SERIE-{rank}"),
            description: "Alimentation double, à l'essai".to_owned(),
            ..DeviceDetails::default()
        }));
    }
    let own = Document::new("Siège", devices, siege.links().to_vec()).unwrap();
    own.with_vlans(siege.vlans().to_vec()).unwrap()
}

/// Le même, avec de tout dans ses détails.
#[cfg(windows)]
fn detailed() -> Document {
    let own = inventory();
    let mut devices = own.devices().to_vec();
    for own in devices.iter_mut().take(3).filter_map(|own| own.details.as_mut()) {
        let own = Arc::make_mut(own);
        own.model = "C9300-48P".to_owned();
        own.system = "IOS XE 17.9.4".to_owned();
        own.room = "Salle 2".to_owned();
        own.role = "Cœur".to_owned();
    }
    let made = Document::new("Siège", devices, own.links().to_vec()).unwrap();
    made.with_vlans(own.vlans().to_vec()).unwrap()
}

/// Le même, avec un numéro qui commence par des zéros.
fn zeros() -> Document {
    let own = inventory();
    let mut devices = own.devices().to_vec();
    devices[0].details = Some(Arc::new(DeviceDetails {
        serial: "00123".to_owned(),
        ..DeviceDetails::default()
    }));
    Document::new("Siège", devices, own.links().to_vec()).unwrap()
}

/// Ce qu'un tableur changerait se dit avec son remède, et s'en va dès que les numéros se masquent.
#[test]
fn les_zeros_du_debut_se_disent() {
    const SAYS: &str = "un tableur enlève les zéros du début";
    let mut bench = bench();
    bench.start_from(zeros());
    begin(&mut bench);
    choose(&mut bench, CSV, "Tableau (.csv)");
    assert!(shows(&bench.window, SAYS));
    hide(&mut bench, "3 numéros de série et d'inventaire");
    assert!(!shows(&bench.window, SAYS));
}

/// Dans notre format comme dans le tableau : la case des numéros suit les noms et les adresses. Décochée, c'est pour cette fois.
#[test]
fn les_numeros_suivent_les_noms_et_les_adresses() {
    const NUMBERS: &str = "3 numéros de série et d'inventaire";
    let is_on = |bench: &Bench| {
        let label = to_hide(&bench.window, NUMBERS);
        let node = last(&bench.window, &label);
        node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    let mut bench = bench();
    bench.start_from(inventory());
    begin(&mut bench);
    for format in [None, Some(CSV)] {
        if let Some(card) = format {
            choose(&mut bench, card, "Tableau (.csv)");
        }
        assert!(!is_on(&bench), "{format:?}");
        hide(&mut bench, "noms d'équipements");
        assert!(is_on(&bench), "{format:?}");
        hide(&mut bench, NUMBERS);
        assert!(!is_on(&bench), "{format:?}");
        hide(&mut bench, "noms d'équipements");
        hide(&mut bench, "adresses IP et MAC");
        assert!(is_on(&bench), "{format:?}");
        hide(&mut bench, "adresses IP et MAC");
        assert!(!is_on(&bench), "{format:?}");
    }
    choose(&mut bench, KYFTOPO, "kyfTopo");
    hide(&mut bench, "adresses IP et MAC");
    let to = bench.folder.at("Masque.kyftopo");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(
        &mut bench,
        "exporté, adresses et numéros de série et d'inventaire masqués.",
    );
    let bytes = std::fs::read(&to).unwrap();
    let opened = kyf_app::files::open(&bytes).unwrap_or_else(|_| panic!("illisible"));
    let devices = opened.session.document().devices();
    let serial = &devices[0].details.as_ref().unwrap().serial;
    assert_eq!(serial, "Numéro 1");
}

#[test]
fn le_tableau_glisse_et_masque_ses_numeros() {
    let mut bench = bench();
    bench.start_from(inventory());
    begin(&mut bench);
    choose(&mut bench, CSV, "Tableau (.csv)");
    let count = bench.window.state().session().document().devices().len();
    assert!(shows(
        &bench.window,
        &format!("{count} lignes, 18 colonnes, à faire glisser")
    ));
    // Le clavier s'arrête sur le tableau, et le fait glisser.
    last(&bench.window, "Aperçu").focus();
    bench.window.run();
    for _ in 0..4 {
        bench.key(Modifiers::NONE, Key::ArrowRight);
        bench.window.run();
    }
    assert_eq!(focused(&bench.window).as_deref(), Some("Aperçu"));
    hide(&mut bench, "3 numéros de série et d'inventaire");
    assert!(shows(&bench.window, "Restent lisibles"));
    let to = bench.folder.at("Plan.csv");
    bench.plan(&[&to]);
    press(&mut bench, CHOOSE);
    done(&mut bench, "exporté, numéros de série et d'inventaire masqués.");
    let text = std::fs::read_to_string(&to).unwrap();
    assert!(text.starts_with('\u{feff}') && text.contains("SW-Core") && !text.contains("ESSAI-SERIE"));
}

/// Écrit les images de ces volets dans le dossier que nomme `KYFTOPO_CAPTURES`. Sans lui, ne fait rien : il faut une carte graphique.
#[cfg(windows)]
#[test]
fn les_images_s_ecrivent_si_on_les_demande() {
    let Some(folder) = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from) else {
        return;
    };
    let _turn = crate::images::TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    type Act = fn(HarnessBuilder<App>) -> Bench;
    let scenes: [(&str, Act); 12] = [
        ("f0-page-et-renvoi", |builder| {
            let mut bench = siege(builder);
            bench.window.state_mut().set_today(TODAY);
            let path = bench.file("Siege.kyftopo", super::presenting::two_pages());
            bench.open(&[&path]);
            bench.window.state_mut().session_mut().go_to_page(1);
            settle(&mut bench.window);
            begin(&mut bench);
            choose(&mut bench, PDF, "PDF");
            sees(&mut bench, "2 sur 2");
            bench
        }),
        ("f1-pdf", |builder| {
            let mut bench = open(builder, &FOUR, PDF);
            sees(&mut bench, "1 sur 4");
            bench
        }),
        ("f2-pages", |builder| {
            let mut bench = open(builder, &FOUR, PDF);
            press(&mut bench, "Pages\u{a0}: Les 4 pages");
            press(&mut bench, "Étage 1, 3 équipements");
            ready(&mut bench);
            sees(&mut bench, "1 sur 3");
            bench
        }),
        ("f3-masque", |builder| {
            let mut bench = open(builder, &FOUR, PDF);
            let label = to_hide(&bench.window, "adresses IP et MAC");
            last(&bench.window, &label).focus();
            bench.window.run();
            hide(&mut bench, "adresses IP et MAC");
            sees(&mut bench, "1 sur 4");
            bench
        }),
        ("f4-page-vide", |builder| {
            let mut bench = open(builder, &[("Salle serveurs", 3), ("Étage 1", 0)], PDF);
            sees(&mut bench, "3 sur 3");
            bench
        }),
        ("f5-illisible", |builder| {
            let mut bench = open(builder, &[("Bâtiment A", 160)], PDF);
            sees(&mut bench, "2 sur 2");
            bench
        }),
        ("f6-tableau", |builder| {
            let mut bench = siege(builder);
            bench.start_from(inventory());
            begin(&mut bench);
            choose(&mut bench, CSV, "Tableau (.csv)");
            hide(&mut bench, "3 numéros de série et d'inventaire");
            bench
        }),
        ("g1-notre-format", |builder| {
            let mut bench = siege(builder);
            bench.start_from(detailed());
            begin(&mut bench);
            hide(&mut bench, "noms d'équipements");
            bench
        }),
        ("g2-tableau-detaille", |builder| {
            let mut bench = siege(builder);
            bench.start_from(detailed());
            begin(&mut bench);
            choose(&mut bench, CSV, "Tableau (.csv)");
            hide(&mut bench, "noms d'équipements");
            bench
        }),
        ("f8-zeros", |builder| {
            let mut bench = siege(builder);
            bench.start_from(zeros());
            begin(&mut bench);
            choose(&mut bench, CSV, "Tableau (.csv)");
            bench
        }),
        ("f9-vlan", |builder| {
            let mut bench = siege(builder);
            let vlan = kyf_app::model::VlanId::new(30);
            bench.window.state_mut().session_mut().follow(vlan);
            settle(&mut bench.window);
            begin(&mut bench);
            choose(&mut bench, PDF, "PDF");
            sees(&mut bench, "1 sur 1");
            bench
        }),
        ("f7-ouvert-ailleurs", |builder| {
            let mut bench = open(builder, &[], PDF);
            let path = bench.folder.at("Reseau du siege.pdf");
            let _held = hold_file(&path);
            bench.plan(&[&path]);
            press(&mut bench, CHOOSE);
            bench.until("le refus", |window| has(window, "Autre nom…"));
            bench
        }),
    ];
    let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
    for (name, act) in scenes.into_iter().filter(|(name, _)| name.contains(&wanted)) {
        for (tone, theme, high) in [
            ("clair", Theme::Light, false),
            ("fonce", Theme::Dark, false),
            ("contraste", Theme::Dark, true),
        ] {
            for size in [[470.0, 540.0], [900.0, 740.0], [1280.0, 800.0]] {
                let mut bench = act(builder(theme, size, 1.0).wgpu());
                theme::set_contrast(&bench.window.ctx, high);
                bench.window.run_steps(12);
                let path = folder.join(format!("{name}-{tone}-{}.png", size[0]));
                bench.window.render().unwrap().save(path).unwrap();
            }
        }
    }
}

/// Ce qui manque tient en une phrase ; la liste entière est au survol, et le lecteur d'écran la lit.
#[test]
fn ce_qui_manque_se_dit_en_entier_au_survol() {
    let mut bench = bench();
    let document = inventory();
    let mut devices = document.devices().to_vec();
    for own in &mut devices {
        own.details = Some(Arc::new(DeviceDetails {
            contact: "Équipe réseau".to_owned(),
            system: "Système 4".to_owned(),
            notes: "à revoir".to_owned(),
            tags: vec!["bâtiment 2".to_owned()],
            ..DeviceDetails::default()
        }));
    }
    let document = Document::new("Siège", devices, document.links().to_vec()).unwrap();
    bench.start_from(document);
    begin(&mut bench);
    choose(&mut bench, CSV, "Tableau (.csv)");
    let whole = {
        let all = bench.window.query_all_by_label_contains("sans câbles, ports, ");
        let all: Vec<String> = all.filter_map(|node| node.accesskit_node().value()).collect();
        assert_eq!(all.len(), 1, "{all:?}");
        all[0].clone()
    };
    for name in ["contacts", "systèmes", "notes d'équipements", "étiquettes"] {
        assert!(whole.contains(name), "{name} : {whole}");
    }
    assert!(
        !whole.contains("zones") && !whole.contains("autres informations"),
        "{whole}"
    );
    bench.window.get_by_label(&whole).hover();
    for _ in 0..40 {
        bench.window.step();
    }
    let count = bench
        .window
        .query_all_by_label_contains("sans câbles, ports, ")
        .count();
    assert_eq!(count, 2, "le survol montre la liste");
}
