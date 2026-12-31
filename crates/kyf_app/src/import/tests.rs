use super::*;
use crate::file_texts;
use crate::tabs::Tabs;
use kyf_storage::{Cause, Step};
use std::fmt::Write;
use std::time::{Duration, Instant};

#[path = "../../../../testdata/visio/pack.rs"]
mod visio_file;

const NOW: Duration = Duration::from_secs(5);

/// Une page draw.io : `devices` rectangles « Borne-1 », « Borne-2 »… et rien d'autre.
fn sheet(name: &str, devices: usize) -> String {
    let mut cells = String::new();
    for rank in 1..=devices {
        write!(
            cells,
            r#"<mxCell id="{name}{rank}" value="Borne-{rank}" style="image;image=img/lib/Laptop_128x128.png;" vertex="1" parent="1"><mxGeometry x="{}" y="0" width="60" height="60" as="geometry"/></mxCell>"#,
            rank * 200
        )
        .unwrap();
    }
    format!(
        r#"<diagram name="{name}"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>{cells}</root></mxGraphModel></diagram>"#
    )
}

fn file(pages: &[(&str, usize)]) -> String {
    let pages = pages.iter().map(|(name, devices)| sheet(name, *devices));
    format!("<mxfile>{}</mxfile>", pages.collect::<String>())
}

fn given(bytes: impl Into<Vec<u8>>) -> Source {
    let bytes = bytes.into();
    Arc::new(move |_| Ok((bytes.clone(), Secrecy::Ordinary)))
}

fn wait(reading: &Reading) -> Result<Draft, Refused> {
    let start = Instant::now();
    loop {
        if let Some(answer) = reading.answer() {
            return answer;
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn lire(name: &str, bytes: impl Into<Vec<u8>>) -> Result<Draft, Refused> {
    wait(&Reading::start(PathBuf::from(name), given(bytes), || {}))
}

fn refusal(name: &str, refused: &Refused) -> texts::Refusal {
    let clock = file_texts::Clock {
        now: file_texts::Moment::utc(NOW),
        local: &file_texts::Moment::utc,
    };
    texts::refusal(Path::new(name), refused, clock).unwrap()
}

#[test]
fn une_page_seule_prend_le_nom_du_fichier() {
    for (name, title) in [
        ("Agence nord.drawio", "Agence nord"),
        ("Agence nord.drawio.XML", "Agence nord"),
        ("Agence nord.xml", "Agence nord"),
        (".drawio", ".drawio"),
        ("é", "é"),
    ] {
        let draft = lire(name, file(&[("Étage 1", 2), ("Légende", 0)])).unwrap();
        assert_eq!(draft.count(), 1);
        let kept = draft.finish();
        let titles: Vec<_> = kept.schemas.iter().map(|(title, _)| &**title).collect();
        assert_eq!(titles, [title]);
        assert_eq!(kept.schemas[0].1.document().title(), title);
    }
}

#[test]
fn chaque_page_devient_un_onglet() {
    let mut tabs = Tabs::default();
    tabs.add(NOW);
    let blank = tabs.shown().unwrap().work();
    let draft = lire(
        "Agence nord.drawio",
        file(&[("Rez", 1), ("Étage 1", 2), ("Vide", 0)]),
    )
    .unwrap();
    tabs.import(draft.finish(), NOW);
    let names: Vec<_> = tabs.all().iter().map(crate::tabs::Tab::name).collect();
    assert_eq!(names, ["Agence nord, Rez", "Agence nord, Étage 1"]);
    assert_eq!(tabs.shown().unwrap().name(), "Agence nord, Rez");
    assert!(tabs.get(blank).is_none());
    // Un brouillon part tout de suite, et rien n'a de fichier.
    assert!(tabs.all().iter().all(|tab| tab.keeping().path().is_none()));
    let demands = tabs.tick(NOW);
    let drafts = demands
        .iter()
        .filter(|one| matches!(one, crate::files::Demand::Recovery(..)));
    assert_eq!(drafts.count(), 2);
    // Le même dessin encore : d'autres noms.
    let draft = lire("Agence nord.drawio", file(&[("Rez", 1), ("Étage 1", 2)])).unwrap();
    tabs.import(draft.finish(), NOW);
    assert_eq!(tabs.shown().unwrap().name(), "Agence nord, Rez 2");
}

#[test]
fn au_dela_de_huit_pages_la_premiere_seule_est_cochee() {
    let names: Vec<String> = (1..=9).map(|number| format!("P{number}")).collect();
    let pages: Vec<_> = names.iter().map(|name| (&**name, 1)).collect();
    let eight = lire("a.drawio", file(&pages[..8])).unwrap();
    assert_eq!((eight.count(), eight.can_keep_more()), (8, false));
    let mut all = vec![("Vide", 0)];
    all.extend(&pages);
    let mut nine = lire("a.drawio", file(&all)).unwrap();
    assert_eq!((nine.count(), nine.can_keep_more()), (1, true));
    assert!(nine.pages()[1].is_kept());
    // Une page sans équipement ne se coche pas.
    nine.keep(0, true);
    assert_eq!(nine.count(), 1);
    nine.keep_all();
    assert_eq!((nine.count(), nine.can_keep_more()), (9, false));
    nine.keep(1, false);
    assert_eq!(texts::taken(&nine), "8 équipements.");
}

#[test]
fn les_formes_des_pages_cochees_se_reunissent() {
    let mut draft = lire("a.drawio", file(&[("Rez", 2), ("Étage", 1)])).unwrap();
    let [shape] = draft.shapes() else { panic!() };
    assert_eq!((shape.count, shape.kind), (3, shape.first));
    assert_eq!(texts::cited(shape), "Borne-1, Borne-2 et 1 autre");
    assert_eq!(
        texts::to_choose(draft.shapes()),
        "À choisir\u{a0}: 1 forme à confirmer, 3 sur le plan"
    );
    draft.choose(0, "switch");
    // Le choix reste quand une page s'en va, puis revient.
    draft.keep(0, false);
    assert_eq!((draft.shapes()[0].count, draft.shapes()[0].kind), (1, "switch"));
    assert_eq!(texts::cited(&draft.shapes()[0]), "Borne-1");
    draft.keep(0, true);
    assert_eq!(draft.shapes()[0].kind, "switch");
    for (_, session) in draft.finish().schemas {
        assert!(
            session
                .document()
                .devices()
                .iter()
                .all(|device| &*device.kind == "switch")
        );
        assert!(!session.document().devices().is_empty());
    }
}

#[test]
fn le_compte_rendu_dit_ce_qui_est_repris_approche_et_laisse() {
    let siege = include_bytes!("../../../../testdata/drawio/siege.drawio");
    let draft = lire("Siège.drawio", *siege).unwrap();
    let taken = texts::taken(&draft);
    assert!(taken.contains("équipements, ") && taken.ends_with('.'), "{taken}");
    let left = draft.left();
    let has = |text: &str| left.iter().any(|line| line.text == text);
    assert!(has("1 zone\u{a0}: «\u{a0}Site de Lyrane\u{a0}»"), "{left:?}");
    assert!(
        has("Données ajoutées à 1 forme\u{a0}: «\u{a0}garantie\u{a0}». Leurs valeurs ne sont pas montrées."),
        "{left:?}"
    );
    // La valeur d'une donnée ne se voit nulle part.
    assert!(!format!("{left:?}{:?}", draft.approximate()).contains("2028"));
}

/// Chaque raison a son singulier et son pluriel, et se trouve dans une seule des deux listes.
#[test]
fn chaque_raison_a_sa_phrase() {
    use drawio::Level;
    for (list, level) in [
        (&texts::APPROXIMATED[..], Level::Approximate),
        (&texts::LEFT_OUT[..], Level::Left),
    ] {
        for (rank, reason) in list.iter().enumerate() {
            assert_eq!(reason.level(), level);
            assert!(!list[..rank].contains(reason));
            let [one, two] = [1, 2].map(|number| texts::line(*reason, number, &[]));
            assert_eq!(one != two, *reason != Reason::KyfrevExtra, "{one}");
        }
    }
    let line = texts::line(Reason::Zone, 9, &["A", "B", "C", "D", "E"]);
    assert_eq!(
        line,
        "9 zones\u{a0}: «\u{a0}A\u{a0}», «\u{a0}B\u{a0}», «\u{a0}C\u{a0}» et 2 autres"
    );
}

#[test]
fn chaque_refus_dit_pourquoi() {
    let storage = |cause| {
        Refused::Storage(StorageError {
            cause,
            step: Step::Read,
            system: None,
        })
    };
    let one = |refused: &Refused| refusal("Plan.drawio", refused);
    assert_eq!(
        one(&Refused::Crash).title,
        "«\u{a0}Plan.drawio\u{a0}» ne s'ouvre pas"
    );
    assert!(one(&storage(Cause::TooLarge)).text[0].contains("32 Mo"));
    assert!(one(&storage(Cause::Held)).retries);
    assert!(!one(&storage(Cause::Missing)).retries);
    for (bytes, said) in [
        (&b"\x89PNG\r\n"[..], "enregistrez le dessin en .drawio"),
        (b"du texte", "Ce n'est pas un dessin de draw.io ni de Visio."),
        (b"<mxlibrary>[]</mxlibrary>", "bibliothèque"),
        (b"<mxfile><diagram>%%%</diagram></mxfile>", "La page 1"),
        (b"<mxfile><diagram", "abîmé ou incomplet"),
        (b"<!DOCTYPE a [<!ENTITY b \"c\">]><mxfile/>", "par sécurité"),
    ] {
        let refused = lire("Plan.drawio", bytes).unwrap_err();
        let text = one(&refused).text.concat();
        assert!(text.contains(said), "{text}");
    }
    let empty = lire("Plan.drawio", file(&[("Vide", 0)])).unwrap_err();
    assert_eq!(
        one(&empty).title,
        "Aucun équipement dans «\u{a0}Plan.drawio\u{a0}»"
    );
}

/// Un fichier d'Office d'avant 2007, ou protégé, avec ce mot dedans.
fn ole(word: &str) -> Vec<u8> {
    let mut bytes = visio::OLD.to_vec();
    bytes.extend(word.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

#[test]
fn un_dessin_visio_s_importe_comme_un_dessin_de_draw_io() {
    // Son nom ne compte pas : c'est son contenu qui dit d'où il vient.
    for name in ["Siège.vsdx", "Siège.xml"] {
        let draft = lire(name, visio_file::pack(&visio_file::SIEGE)).unwrap();
        assert_eq!(draft.program(), Program::Visio);
        assert_eq!(texts::columns(draft.program())[0], "Forme dans Visio");
        let kept = draft.finish();
        assert!(kept.schemas.iter().all(|(name, _)| name.starts_with("Siège")));
        assert!(kept.schemas.iter().all(|(name, _)| !name.contains('.')));
        assert!(!kept.schemas[0].1.document().links().is_empty());
    }
}

/// Tout ce que la lecture de Visio compte se lit : rien ne se perd sans être dit.
#[test]
fn le_compte_rendu_d_un_dessin_visio_dit_tout() {
    let draft = lire("Siège.vsdx", visio_file::pack(&visio_file::SIEGE)).unwrap();
    let said: Vec<Reason> = draft
        .approximate()
        .iter()
        .chain(draft.left())
        .map(|line| line.reason)
        .collect();
    let pages = draft.pages().iter().map(|page| &page.report);
    for note in pages.chain([&draft.apart]).flat_map(Report::notes) {
        assert!(said.contains(&note.reason), "{:?}", note.reason);
    }
    let line = texts::line(Reason::BackgroundPage, 1, &["Cartouche"]);
    assert_eq!(line, "1 page d'arrière-plan\u{a0}: «\u{a0}Cartouche\u{a0}»");
}

/// Un dessin Visio de ces pages : leur nom, leurs attributs, leurs formes. `more` : d'autres parties.
fn visio_pages(pages: &[(&str, &str, &str)], more: &[(&str, &str)]) -> Vec<u8> {
    let space = "xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\"";
    let own = visio_file::SIEGE.iter();
    let own =
        own.filter(|(name, _)| !name.starts_with("visio/pages/") && more.iter().all(|(own, _)| own != name));
    let mut parts: Vec<(String, Vec<u8>)> = own
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect();
    let (mut list, mut links) = (String::new(), String::new());
    for (rank, (name, attributes, shapes)) in pages.iter().enumerate() {
        write!(
            list,
            "<Page ID=\"{rank}\" Name=\"{name}\" {attributes}><PageSheet/><Rel r:id=\"r{rank}\"/></Page>"
        )
        .unwrap();
        write!(
            links,
            "<Relationship Id=\"r{rank}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" \
             Target=\"p{rank}.xml\"/>"
        )
        .unwrap();
        let page = format!("<PageContents {space}><Shapes>{shapes}</Shapes></PageContents>");
        parts.push((format!("visio/pages/p{rank}.xml"), page.into_bytes()));
    }
    let list = format!("<Pages {space} xmlns:r=\"http://r\">{list}</Pages>");
    let relations = "xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"";
    let links = format!("<Relationships {relations}>{links}</Relationships>");
    parts.push(("visio/pages/pages.xml".to_owned(), list.into_bytes()));
    parts.push(("visio/pages/_rels/pages.xml.rels".to_owned(), links.into_bytes()));
    parts.extend(
        more.iter()
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())),
    );
    let parts: Vec<(&str, &[u8])> = parts.iter().map(|(name, bytes)| (&**name, &**bytes)).collect();
    visio_file::pack(&parts)
}

/// Un switch, et une page qui n'a qu'un texte.
const SWITCH: &str = "<Shape ID=\"1\" Type=\"Group\" Master=\"3\"><Cell N=\"PinX\" V=\"2\"/><Cell N=\"PinY\" V=\"5\"/>\
                      <Text>SW</Text></Shape>";
const SUMMARY: &str = "<Shape ID=\"1\" Type=\"Shape\"><Cell N=\"PinX\" V=\"2\"/><Cell N=\"PinY\" V=\"5\"/>\
                       <Text>Sommaire</Text></Shape>";

fn left_out(draft: &Draft) -> Vec<&str> {
    draft.left().iter().map(|line| &*line.text).collect()
}

/// Ce qui vaut pour tout le fichier se dit, quelles que soient les pages cochées.
#[test]
fn ce_qui_n_est_d_aucune_page_se_dit_toujours() {
    let comments = String::from_utf8(visio_file::SIEGE[3].1.to_vec()).unwrap().replace(
        "</Relationships>",
        "<Relationship Id=\"rId99\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/comments\" \
         Target=\"comments.xml\"/></Relationships>",
    );
    let more = [
        ("visio/_rels/document.xml.rels", &*comments),
        ("visio/data/connections.xml", "Password=TEMOIN"),
        ("visio/comments.xml", "<Comments/>"),
    ];
    let pages = [
        ("Sommaire", "", SUMMARY),
        ("Plan", "", SWITCH),
        ("Rez", "", SWITCH),
        ("Fond perdu", "Background=\"1\"", SUMMARY),
    ];
    let mut draft = lire("Plan.vsdx", visio_pages(&pages, &more)).unwrap();
    let all = [
        "1 page d'arrière-plan\u{a0}: «\u{a0}Fond perdu\u{a0}»",
        "1 connexion à des données, jamais ouverte",
        "1 objet que kyfTopo ne connaît pas",
    ];
    assert!(!draft.pages()[0].is_kept());
    assert_eq!(left_out(&draft), all);
    draft.keep(1, false);
    assert_eq!(left_out(&draft), all);
    draft.keep(2, false);
    assert_eq!(left_out(&draft), all);
}

/// Un arrière-plan partagé par trois pages compte pour un.
#[test]
fn un_arriere_plan_partage_compte_pour_un() {
    let shared = "BackPage=\"3\"";
    let pages = [
        ("A", shared, SWITCH),
        ("B", shared, SWITCH),
        ("C", shared, SWITCH),
        ("Cartouche", "Background=\"1\"", SUMMARY),
    ];
    let draft = lire("Plan.vsdx", visio_pages(&pages, &[])).unwrap();
    assert_eq!(
        left_out(&draft),
        ["1 page d'arrière-plan\u{a0}: «\u{a0}Cartouche\u{a0}»"]
    );
}

/// Un fichier trop gros pour être lu nomme le bon programme, d'après son nom.
#[test]
fn un_fichier_trop_gros_nomme_son_programme() {
    for (name, program) in [
        ("Plan.vsdx", "Visio"),
        ("Plan.VSDM", "Visio"),
        ("Plan.vsd", "Visio"),
        ("Plan.drawio", "draw.io"),
        ("Plan.xml", "draw.io"),
    ] {
        let error = StorageError {
            cause: Cause::TooLarge,
            step: Step::Read,
            system: None,
        };
        let text = refusal(name, &Refused::Storage(error)).text.concat();
        assert!(
            text.contains(&format!("pour un dessin {program}.")),
            "{name} : {text}"
        );
    }
}

/// Un fichier à macros ou trop ancien dit comment en faire un fichier qui se lit.
#[test]
fn chaque_refus_d_un_fichier_visio_dit_quoi_faire() {
    let mut macros = visio_file::SIEGE.to_vec();
    macros.push(("visio/vbaProject.bin", b"rien"));
    let mut template = visio_file::SIEGE.to_vec();
    let types = String::from_utf8(template[0].1.to_vec()).unwrap();
    let types = types.replace("visio.drawing.main", "visio.template.main");
    template[0].1 = types.as_bytes();
    let whole = visio_file::pack(&visio_file::SIEGE);
    for (bytes, title, said) in [
        (
            visio_file::pack(&macros),
            "Ce fichier contient des macros",
            "3. Importez le nouveau fichier.",
        ),
        (
            ole("VisioDocument"),
            "Format Visio trop ancien",
            "Dessin Visio (*.vsdx)",
        ),
        (
            b"<?xml version=\"1.0\"?><VisioDocument/>".to_vec(),
            "Format Visio trop ancien",
            "2013 ou plus récent",
        ),
        (
            ole("EncryptedPackage"),
            "Ce fichier est protégé",
            "une copie sans protection",
        ),
        (ole("WordDocument"), "ne s'ouvre pas", "ni de Visio"),
        (
            visio_file::pack(&[("word/a.xml", b"<a/>")]),
            "ne s'ouvre pas",
            "ni de Visio",
        ),
        (
            visio_file::pack(&template),
            "ne s'ouvre pas",
            "un gabarit ou un modèle",
        ),
        (
            whole[..whole.len() / 2].to_vec(),
            "ne s'ouvre pas",
            "abîmé ou incomplet",
        ),
    ] {
        let refused = lire("Plan.vsdx", bytes).unwrap_err();
        let refusal = refusal("Plan.vsdx", &refused);
        assert!(refusal.title.contains(title), "{refusal:?}");
        let text = refusal.text.join("\n");
        assert!(text.contains(said), "{text}");
        assert!(!text.contains("Dans draw.io"), "{text}");
        assert!(!refusal.retries);
    }
    let error = StorageError {
        cause: Cause::TooLarge,
        step: Step::Read,
        system: None,
    };
    let refusal = refusal("Plan.vsdx", &Refused::Storage(error));
    assert!(
        refusal.text[0].contains("32 Mo au plus pour un dessin Visio"),
        "{refusal:?}"
    );
}

#[test]
fn arreter_rend_la_main_et_ne_donne_rien() {
    let (gate, held) = channel::<()>();
    let held = Mutex::new(held);
    let source: Source = Arc::new(move |_| {
        let _ = held.lock().unwrap().recv();
        Ok((file(&[("Rez", 1)]).into_bytes(), Secrecy::Encrypted))
    });
    let reading = Reading::start(PathBuf::from("a.drawio"), Arc::clone(&source), || {});
    assert!(reading.answer().is_none() && reading.progress().is_none());
    // Le fil est retenu par le disque : l'arrêter n'attend pas.
    drop(reading);
    gate.send(()).unwrap();
    gate.send(()).unwrap();
    let reading = Reading::start(PathBuf::from("a.drawio"), source, || {});
    let draft = wait(&reading).unwrap();
    assert_eq!(reading.progress().unwrap().name, "Rez");
    // Un dessin chiffré donne des brouillons chiffrés.
    assert_eq!(draft.finish().secrecy, Secrecy::Encrypted);
}

/// Une erreur ne montre jamais le dossier d'où vient le dessin.
#[test]
fn un_compte_rendu_ne_dit_pas_son_chemin() {
    let path = Path::new("dossier-prive").join("a.drawio");
    let reading = Reading::start(path, given(file(&[("Rez", 1)])), || {});
    let draft = wait(&reading).unwrap();
    assert!(!format!("{draft:?}{}", texts::origin(&draft)).contains("prive"));
}
