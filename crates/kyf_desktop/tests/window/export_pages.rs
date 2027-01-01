//! Les pages d'un dessin, et le fichier de retour pour kyfRev. Tous les réseaux sont inventés.

use super::export_sheets::{FOUR, book};
use super::*;
use kyf_app::model::{End, Interface, Link, Medium, Page, Presence};

const LIST: &str = "Pages\u{a0}: Les 4 pages";

/// Quatre pages : un cœur sur les deux premières, et un câble qui va de l'une à l'autre.
fn joined() -> Document {
    let own = book(&FOUR);
    let (mut devices, mut links) = (own.devices().to_vec(), own.links().to_vec());
    let pages: Vec<Page> = own.pages().to_vec();
    let first = devices
        .iter()
        .position(|device| device.name == "SW-Core")
        .unwrap();
    devices[first].elsewhere = vec![Presence {
        page: pages[1].id.clone(),
        position: Position { x: 190.0, y: 260.0 },
    }];
    let end = |device: &str| End {
        device: devices.iter().find(|own| own.name == device).unwrap().id.clone(),
        interface: None,
    };
    for (rank, (a, b, page)) in [("SW-Core", "SW-2-2", 1), ("SW-Core", "SW-3-1", 0)]
        .into_iter()
        .enumerate()
    {
        let mut link = Link::new(ObjectId::new(format!("x{rank}")), end(a), end(b), Medium::Copper);
        link.page = Some(pages[page].id.clone());
        links.push(link);
    }
    Document::paged(own.title(), pages, devices, links)
        .unwrap()
        .with_vlans(own.vlans().to_vec())
        .unwrap()
        .with_cabling(own.cabling())
        .with_labels(own.labels())
}

fn open(builder: HarnessBuilder<App>, document: Document, (card, line): (&str, &str)) -> Bench {
    let mut bench = siege(builder);
    let path = bench.file("Reseau du siege.kyftopo", document);
    bench.open(&[&path]);
    settle(&mut bench.window);
    begin(&mut bench);
    choose(&mut bench, card, line);
    bench
}

fn small() -> HarnessBuilder<App> {
    builder(Theme::Light, [1280.0, 800.0], 1.0)
}

/// Les noms des pages de ce dessin.
fn page_names(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let parts = text.split("<diagram ").skip(1);
    let name = |part: &str| {
        part.split("name=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    parts.map(name).collect()
}

/// Toutes les pages sont cochées d'office ; en décocher une l'enlève du fichier, et l'aperçu dit laquelle il montre.
#[test]
fn les_pages_d_un_dessin_se_choisissent() {
    for (card, line) in [(DRAWIO, "draw.io"), (VISIO, "Visio (.vsdx)")] {
        let mut bench = open(small(), joined(), (card, line));
        assert!(has(&bench.window, LIST), "{card}");
        assert!(shows(&bench.window, "Page 1 sur 4"), "{card}");
        press(&mut bench, LIST);
        press(&mut bench, "Étage 1, 3 équipements");
        ready(&mut bench);
        assert!(has(&bench.window, "Pages\u{a0}: 3 pages") && shows(&bench.window, "Page 1 sur 3"));
        bench.key(Modifiers::NONE, Key::Escape);
        bench.window.run();
        assert!(has(&bench.window, TITLE));
        assert_eq!(focused(&bench.window).as_deref(), Some("Pages\u{a0}: 3 pages"));
        if card == DRAWIO {
            let to = bench.folder.at("Plan.drawio");
            bench.plan(&[&to]);
            press(&mut bench, CHOOSE);
            done(&mut bench, "exporté");
            assert_eq!(page_names(&to), ["Vue d'ensemble", "Salle serveurs", "Étage 2"]);
            // Les pages d'un schéma ne valent pas pour la fois suivante.
            begin(&mut bench);
            assert!(has(&bench.window, LIST));
        }
    }
}

/// Une seule page : rien à choisir. Une image et le nôtre n'ont pas ce choix.
#[test]
fn le_choix_des_pages_n_est_que_la_ou_il_sert() {
    let mut bench = siege(small());
    begin(&mut bench);
    choose(&mut bench, DRAWIO, "draw.io");
    let chooses = |window: &Window| {
        window
            .query_all_by_label_contains("Pages\u{a0}: ")
            .next()
            .is_some()
    };
    assert!(!chooses(&bench.window) && !shows(&bench.window, "Page 1 sur 1"));
    for card in [KYFTOPO, KYFREV, SVG, PNG, CSV] {
        let mut bench = open(small(), joined(), (DRAWIO, "draw.io"));
        assert!(chooses(&bench.window));
        press(&mut bench, card);
        ready(&mut bench);
        assert!(!chooses(&bench.window), "{card}");
    }
}

/// Ce que dit l'avertissement de ce format, ligne par ligne.
fn warning(window: &Window, format: Format) -> Vec<String> {
    let nodes = window.root().children_recursive();
    // Un texte a une valeur, et un bouton un nom.
    let texts = nodes.filter_map(|node| {
        let node = node.accesskit_node();
        node.label().or_else(|| node.value())
    });
    let after = texts.skip_while(|text| text != texts::change(format)).skip(1);
    after.take_while(|text| !text.starts_with("Voir ")).collect()
}

/// Le bouton qui en montre la suite.
fn more(window: &Window) -> String {
    let nodes = window.root().children_recursive();
    let mut labels = nodes.filter_map(|node| node.accesskit_node().label());
    labels.find(|label| label.starts_with("Voir les ")).unwrap()
}

/// Décoche « Étage 1 », que nomme un renvoi.
fn leave_one(bench: &mut Bench) {
    last(&bench.window, LIST).focus();
    bench.window.run();
    press(bench, LIST);
    press(bench, "Étage 1, 3 équipements");
    ready(bench);
    bench.key(Modifiers::NONE, Key::Escape);
    bench.window.run();
}

/// Deux pages que Visio ne prendrait pas ensemble : les mêmes équipements sur l'une et sur l'autre.
#[cfg(windows)]
fn heavy() -> Document {
    let own = kyf_app::samples::generated(1_600).unwrap();
    let pages = ["Étage 1", "Étage 2"].map(|name| Page {
        id: ObjectId::new(name),
        name: name.to_owned(),
    });
    let mut devices = own.devices().to_vec();
    for device in &mut devices {
        device.elsewhere = vec![Presence {
            page: pages[1].id.clone(),
            position: device.position,
        }];
    }
    Document::paged("Campus", pages.into(), devices, own.links().to_vec()).unwrap()
}

/// Ce que l'on choisit passe avant ce qui en découle, à toutes les tailles.
#[test]
fn les_pages_passent_avant_l_avertissement() {
    for size in [[470.0, 540.0], [900.0, 740.0], [1280.0, 800.0]] {
        for (card, line, format) in [
            (DRAWIO, "draw.io", Format::DrawIo),
            (VISIO, "Visio (.vsdx)", Format::Visio),
        ] {
            let bench = open(builder(Theme::Light, size, 1.0), joined(), (card, line));
            let top = |label: &str| last(&bench.window, label).rect().top();
            assert!(top(LIST) < top(texts::change(format)), "{card} à {size:?}");
        }
    }
}

/// Quatre lignes, les plus graves, puis un bouton pour les autres : à la souris et au clavier, qui reste sur lui.
#[test]
fn l_avertissement_se_replie_apres_quatre_lignes() {
    for size in [[470.0, 540.0], [1280.0, 800.0]] {
        let mut bench = open(
            builder(Theme::Light, size, 1.0),
            joined(),
            (VISIO, "Visio (.vsdx)"),
        );
        leave_one(&mut bench);
        let first = warning(&bench.window, Format::Visio);
        assert_eq!(first.len(), 4, "{first:?}");
        // Le cœur est sur deux pages, et chacune a son renvoi.
        assert_eq!(first[0], "2 renvois nomment des pages non cochées");
        let more = more(&bench.window);

        // On y arrive par Tab depuis les pages, juste au-dessus.
        last(&bench.window, "Pages\u{a0}: 3 pages").focus();
        bench.window.run();
        bench.key(Modifiers::NONE, Key::Tab);
        bench.window.run();
        assert_eq!(focused(&bench.window).as_deref(), Some(&*more));
        bench.key(Modifiers::NONE, Key::Enter);
        bench.window.run();
        let all = warning(&bench.window, Format::Visio);
        assert_eq!(more, texts::more(all.len() - 4), "{all:?}");
        assert_eq!(all[..4], first[..]);
        assert_eq!(focused(&bench.window).as_deref(), Some(texts::FEWER));
        let place = last(&bench.window, texts::FEWER).rect();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        assert!(screen.contains_rect(place), "le bouton se voit : {place:?}");
        bench.key(Modifiers::NONE, Key::Space);
        bench.window.run();
        assert_eq!(warning(&bench.window, Format::Visio), first);
        assert_eq!(focused(&bench.window).as_deref(), Some(&*more));
        press(&mut bench, &more);
        assert_eq!(warning(&bench.window, Format::Visio), all);
    }
}

/// Le nom d'un fichier qui existe : aucun remplacement n'est proposé, même si Windows a déjà eu un oui.
#[test]
fn le_fichier_pour_kyfrev_est_toujours_un_nouveau_fichier() {
    let mut bench = open(small(), joined(), (KYFREV, "kyfRev (.json)"));
    assert!(shows(&bench.window, "Dans kyfRev, ceci change\u{a0}:"));
    assert!(shows(&bench.window, texts::EVERY_PAGE));
    let there = bench.folder.at("Agence.json");
    std::fs::write(&there, b"l'original").unwrap();
    bench.plan(&[&there]);
    press(&mut bench, CHOOSE);
    bench.until("le refus", |window| {
        has(window, "«\u{a0}Agence.json\u{a0}» n'est pas écrit")
    });
    bench.window.run();
    assert!(!has(&bench.window, "Remplacer"));
    assert_eq!(std::fs::read(&there).unwrap(), b"l'original");
    let other = bench.folder.at("Agence 2.json");
    bench.plan(&[&other]);
    press(&mut bench, "Choisir un autre nom…");
    done(&mut bench, "exporté");
    let bytes = std::fs::read(&other).unwrap();
    assert!(bytes.starts_with(b"{") && std::fs::read(&there).unwrap() == b"l'original");
}

fn crowded() -> Document {
    let mut document = joined().devices().to_vec();
    document.truncate(1);
    document[0].interfaces = (0..300)
        .map(|rank| Interface::new(ObjectId::new(format!("i{rank}")), format!("Gi1/0/{rank}")))
        .collect();
    document[0].page = None;
    document[0].elsewhere.clear();
    Document::new("Plan", document, Vec::new()).unwrap()
}

/// Une limite dépassée se dit avec ses deux nombres, et rien ne part.
#[test]
fn une_limite_de_kyfrev_arrete_l_export() {
    let mut bench = siege(small());
    bench.start_from(crowded());
    begin(&mut bench);
    press(&mut bench, KYFREV);
    bench.until("le refus", |window| {
        window
            .query_all_by_label_contains("a 300 ports, et kyfRev en accepte 256 au plus")
            .next()
            .is_some()
    });
    assert!(!is_ready(&bench.window));
    // Les autres formats, eux, sortent.
    press(&mut bench, DRAWIO);
    ready(&mut bench);
    assert!(is_ready(&bench.window));
}

/// Écrit les images dans le dossier que nomme `KYFTOPO_CAPTURES`. Sans lui, ne fait rien : il faut une carte graphique.
#[cfg(windows)]
#[test]
fn les_images_des_pages_s_ecrivent_si_on_les_demande() {
    let Some(folder) = std::env::var_os("KYFTOPO_CAPTURES").map(PathBuf::from) else {
        return;
    };
    let _turn = crate::images::TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    type Act = fn(HarnessBuilder<App>) -> Bench;
    let drawio = |builder| open(builder, joined(), (DRAWIO, "draw.io"));
    let scenes: [(&str, Act); 12] = [
        ("w12-kyftopo", |builder| {
            let mut bench = siege(builder);
            let path = bench.file("Reseau du siege.kyftopo", joined());
            bench.open(&[&path]);
            settle(&mut bench.window);
            begin(&mut bench);
            bench
        }),
        ("w1-drawio", drawio),
        ("w2-visio-pages", |builder| {
            let mut bench = open(builder, joined(), (VISIO, "Visio (.vsdx)"));
            last(&bench.window, LIST).focus();
            bench.window.run();
            press(&mut bench, LIST);
            press(&mut bench, "Étage 1, 3 équipements");
            ready(&mut bench);
            bench
        }),
        ("w3-kyfrev", |builder| {
            open(builder, joined(), (KYFREV, "kyfRev (.json)"))
        }),
        ("w4-kyfrev-masque", |builder| {
            let mut bench = open(builder, joined(), (KYFREV, "kyfRev (.json)"));
            let label = to_hide(&bench.window, "noms d'équipements");
            last(&bench.window, &label).focus();
            bench.window.run();
            hide(&mut bench, "noms d'équipements");
            bench
        }),
        ("w5-kyfrev-refus", |builder| {
            let mut bench = siege(builder);
            bench.start_from(crowded());
            begin(&mut bench);
            if has(&bench.window, KYFREV) {
                press(&mut bench, KYFREV);
            } else {
                press(&mut bench, &format!("Format\u{a0}: {KYFTOPO}"));
                press(&mut bench, "kyfRev (.json)");
            }
            bench.until("le refus", |window| {
                window.query_all_by_label_contains("a 300 ports").next().is_some()
            });
            bench
        }),
        ("w7-visio-replie", |builder| {
            let mut bench = open(builder, joined(), (VISIO, "Visio (.vsdx)"));
            leave_one(&mut bench);
            bench
        }),
        ("w8-visio-ouvert", |builder| {
            let mut bench = open(builder, joined(), (VISIO, "Visio (.vsdx)"));
            leave_one(&mut bench);
            let more = more(&bench.window);
            press(&mut bench, &more);
            bench
        }),
        ("w9-drawio-masque", |builder| {
            let mut bench = open(builder, joined(), (DRAWIO, "draw.io"));
            leave_one(&mut bench);
            hide(&mut bench, "noms d'équipements");
            bench
        }),
        ("w10-visio-trop-gros", |builder| {
            let mut bench = siege(builder);
            bench.start_from(heavy());
            begin(&mut bench);
            if has(&bench.window, VISIO) {
                press(&mut bench, VISIO);
            } else {
                press(&mut bench, &format!("Format\u{a0}: {KYFTOPO}"));
                press(&mut bench, "Visio (.vsdx)");
            }
            bench.until("le refus", |window| {
                window.query_all_by_label_contains("Décochez-en").next().is_some()
            });
            bench
        }),
        ("w11-svg", |builder| open(builder, joined(), (SVG, "Image SVG"))),
        ("w6-nom-pris", |builder| {
            let mut bench = open(builder, joined(), (KYFREV, "kyfRev (.json)"));
            let there = bench.folder.at("Agence.json");
            std::fs::write(&there, b"ancien").unwrap();
            bench.plan(&[&there]);
            press(&mut bench, CHOOSE);
            bench.until("le refus", |window| has(window, "Choisir un autre nom…"));
            bench
        }),
    ];
    let wanted = std::env::var("KYFTOPO_SCENE").unwrap_or_default();
    for (name, act) in scenes.into_iter().filter(|(name, _)| name.contains(&wanted)) {
        for (tone, theme) in [("clair", Theme::Light), ("fonce", Theme::Dark)] {
            for size in [[470.0, 540.0], [900.0, 740.0], [1280.0, 800.0]] {
                let mut bench = act(builder(theme, size, 1.0).wgpu());
                bench.window.run_steps(12);
                let path = folder.join(format!("{name}-{tone}-{}.png", size[0]));
                bench.window.render().unwrap().save(path).unwrap();
            }
        }
    }
}

/// Étroite, la liste va jusqu'aux boutons tant que rien n'est masqué : la place de « Restent lisibles » ne se garde qu'avec la phrase. Les
/// boutons ne bougent pas quand elle vient.
#[test]
fn la_liste_va_jusqu_aux_boutons() {
    let mut bench = open(
        builder(Theme::Light, [470.0, 540.0], 1.0),
        joined(),
        (VISIO, "Visio (.vsdx)"),
    );
    leave_one(&mut bench);
    let more = more(&bench.window);
    press(&mut bench, &more);
    let button = last(&bench.window, CHOOSE).rect();
    let low = last(&bench.window, texts::FEWER).rect().bottom();
    assert!(button.top() - low < 50.0, "{} de vide", button.top() - low);
    hide(&mut bench, "noms d'équipements");
    assert_eq!(last(&bench.window, CHOOSE).rect(), button);
    let nodes = bench.window.root().children_recursive();
    let mut lines = nodes.filter(|node| {
        let said = node.accesskit_node().value();
        said.is_some_and(|said| said.starts_with("Restent lisibles"))
    });
    let line = lines.next().unwrap().rect();
    assert!(line.bottom() <= button.top(), "{line:?}");
}

/// L'anneau du clavier autour des pages se voit en entier, même en haut de ce qui défile.
#[test]
fn l_anneau_des_pages_n_est_pas_coupe() {
    for size in [[900.0, 740.0], [1280.0, 800.0]] {
        let mut bench = open(
            builder(Theme::Light, size, 1.0),
            joined(),
            (VISIO, "Visio (.vsdx)"),
        );
        last(&bench.window, LIST).focus();
        bench.window.run();
        let button = last(&bench.window, LIST).rect().top();
        let format = last(&bench.window, "Format").rect().top();
        assert!(button >= format + 3.0, "{size:?} : {button} sous {format}");
    }
}
