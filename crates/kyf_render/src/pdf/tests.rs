use super::reader::{Reader, Said};
use super::*;
use crate::sheet::{Blank, Block, Entry, Mark, Paper};
use crate::{Ground, Picture};
use kyf_scene::font::Face;
use kyf_scene::label::{Frame, Label, Line, NAME_SIZE, Owner, Row, Side, TEXT_SIZE};
use kyf_scene::path::Path;
use kyf_scene::sign::{self, Sign};
use kyf_scene::theme::Theme;
use kyf_scene::{Item, NAMES_FROM, Point, Rect, Scene, Shape, Stroke, Token};
use std::cell::Cell;

const NAMES: [&str; 6] = [
    "SW-Étage-1",
    "Cœur → réseau",
    "office ffi fl",
    "Łódź, Ω, Журнал",
    "10.20.30.1/24",
    "nœud «\u{a0}é\u{a0}»",
];

pub fn never() -> bool {
    false
}

fn name(text: &str, at: Point) -> Item {
    let line = Line::new(text, Face::Strong, NAME_SIZE, Token::Text);
    let label = Label::beside(
        Owner::Device,
        Point::new(at.x, at.y + 26.0),
        Side::Below,
        0.0,
        vec![line].into(),
        NAMES_FROM,
    );
    Item::label("a".into(), label)
}

fn tag(text: &str, at: Point, tinted: bool) -> Item {
    let line = Line::new(text, Face::Mono, TEXT_SIZE, Token::Text);
    let token = if tinted { Token::Fiber } else { Token::Second };
    Item::label(
        "a".into(),
        Label::framed(
            at,
            line,
            Frame {
                token,
                tinted,
                alert: false,
            },
            Row::ALONE,
            0.0,
        ),
    )
}

fn icon(kind: &str, at: Point) -> Item {
    let rect = Rect::from_points(
        Point::new(at.x - 24.0, at.y - 24.0),
        Point::new(at.x + 24.0, at.y + 24.0),
    );
    Item {
        object: "a".into(),
        bounds: rect,
        shape: Shape::Icon {
            kind: kind.into(),
            rect,
            mark: None,
        },
    }
}

fn cable(from: Point, to: Point, token: Token, dash: Option<[f64; 4]>) -> Item {
    let stroke = Stroke {
        token,
        width: 3.5,
        dash,
    };
    Item::path("a".into(), Path::line(&[from, to]).unwrap(), stroke)
}

/// Un réseau inventé : chaque dessin du catalogue, chaque nom, et des câbles.
pub fn network() -> Scene {
    let mut items = Vec::new();
    let place = |rank: usize| {
        Point::new(
            100.0 + 130.0 * (rank % 10) as f64,
            100.0 + 110.0 * (rank / 10) as f64,
        )
    };
    for rank in 1..kyf_catalog::all().len() {
        let dash = (rank % 3 == 0).then_some([14.0, 3.0, 14.0, 3.0]);
        let token = if rank % 2 == 0 {
            Token::Fiber
        } else {
            Token::Copper
        };
        items.push(cable(place(rank - 1), place(rank), token, dash));
    }
    for (rank, kind) in kyf_catalog::all().iter().enumerate() {
        items.push(icon(kind.key, place(rank)));
        items.push(name(NAMES[rank % NAMES.len()], place(rank)));
        let at = place(rank);
        items.push(tag("Gi0/1", Point::new(at.x + 60.0, at.y), rank % 2 == 0));
    }
    Scene {
        items,
        ..Scene::default()
    }
}

fn block() -> Block {
    Block {
        title: "Réseau du siège".into(),
        rank: "1 / 1".into(),
        page: "Étage 1".into(),
        date: "01/01/2027".into(),
        author: "Équipe réseau".into(),
    }
}

fn legend() -> Vec<Vec<Entry>> {
    let stroke = Stroke {
        token: Token::Fiber,
        width: 3.5,
        dash: Some([14.0, 3.0, 14.0, 3.0]),
    };
    let entry = |mark, text: &str| Entry {
        mark,
        text: text.into(),
    };
    vec![
        vec![entry(Mark::Cable(stroke), "Fibre multimode")],
        vec![
            entry(
                Mark::Label("U 10".into(), Some(Token::Fiber)),
                "VLAN 10, Bureautique",
            ),
            entry(Mark::Letter("T".into()), "VLAN tagués"),
            entry(Mark::Label("T 20".into(), None), "VLAN 20, Téléphonie"),
        ],
    ]
}

fn sheet(scene: &Scene, paper: Paper) -> Sheet {
    let plan = Picture::new(scene, Theme::Light, Ground::Nothing);
    Sheet::plan(
        Blank::of(paper, plan.as_ref()),
        plan.as_ref(),
        Some(&block()),
        Some(&legend()),
    )
}

fn read(sheets: &[Sheet], about: About<'_>) -> Reader {
    Reader::open(&pdf(sheets, about, &never).unwrap())
}

/// Les textes du SVG de la feuille, et où commence et finit chaque signe, en points.
fn drawn(sheet: &Sheet) -> Vec<(String, Vec<(f64, f64)>)> {
    fn walk(group: &resvg::usvg::Group, all: &mut Vec<(String, Vec<(f64, f64)>)>) {
        for node in group.children() {
            match node {
                resvg::usvg::Node::Group(own) => walk(own, all),
                resvg::usvg::Node::Text(text) => {
                    let said = text.chunks().iter().map(|chunk| chunk.text()).collect();
                    let whole = text.abs_transform();
                    let glyphs = text.layouted().iter().flat_map(|span| &span.positioned_glyphs);
                    let at = glyphs.map(|glyph| {
                        let place = whole.pre_concat(glyph.outline_transform());
                        (f64::from(place.tx) * POINT, f64::from(place.ty) * POINT)
                    });
                    all.push((said, at.collect()));
                }
                _ => {}
            }
        }
    }
    let mut all = Vec::new();
    for tree in sheet.trees(&never).unwrap() {
        walk(tree.root(), &mut all);
    }
    all
}

/// Le texte extrait est celui qui est dessiné, signe par signe et à un dixième de point de sa place.
fn same_texts(sheet: &Sheet, said: &[Said]) {
    let drawn = drawn(sheet);
    assert_eq!(drawn.len(), said.len());
    for ((text, places), said) in drawn.iter().zip(said) {
        assert_eq!(*text, said.text);
        assert_eq!(places.len(), said.signs.len(), "{text}");
        for (place, sign) in places.iter().zip(&said.signs) {
            let far = (place.0 - sign.at.0).hypot(place.1 - sign.at.1);
            assert!(far < 0.1, "« {} » de « {text} » à {far}", sign.text);
        }
    }
}

#[test]
fn le_texte_se_cherche_et_se_copie() {
    let sheet = sheet(&network(), Paper::A4);
    let own = read(std::slice::from_ref(&sheet), About::default());
    let said = own.texts(own.pages()[0]);
    same_texts(&sheet, &said);
    for name in NAMES {
        assert!(said.iter().any(|said| said.text == name), "« {name} » manque");
    }
    for text in [
        "Réseau du siège",
        "1 / 1",
        "Étage 1",
        "Équipe réseau",
        "VLAN 20, Téléphonie",
        "U 10",
    ] {
        assert!(said.iter().any(|said| said.text == text), "« {text} » manque");
    }
}

/// « ffi » peut se dessiner d'un seul signe : copié, il redonne ses trois lettres.
#[test]
fn une_ligature_rend_ses_lettres() {
    let shared = |texts: &[&str]| super::ink::shared(texts.iter().copied());
    assert_eq!(shared(&["a", "ffi", "e"]), ["a", "ffi", "e"]);
    // Plusieurs dessins pour un morceau de texte : chacun sa lettre, et rien de perdu s'il y a moins de lettres que de dessins.
    assert_eq!(shared(&["", "", "abc"]), ["a", "b", "c"]);
    assert_eq!(shared(&["", "", "", "ab"]), ["a", "", "", "b"]);
    assert_eq!(shared(&["", "é"]), ["", "é"]);
}

#[test]
fn un_signe_absent_de_la_police_garde_son_texte() {
    let scene = Scene {
        items: ["交換機-1", "مرحبا 12", "🙂 é", "e\u{301}tage"]
            .iter()
            .enumerate()
            .map(|(rank, text)| name(text, Point::new(0.0, 60.0 * rank as f64)))
            .collect(),
        ..Scene::default()
    };
    let sheet = sheet(&scene, Paper::A4);
    let own = read(std::slice::from_ref(&sheet), About::default());
    let said = own.texts(own.pages()[0]);
    for text in ["交換機-1", "مرحبا 12", "🙂 é", "e\u{301}tage"] {
        assert!(said.iter().any(|said| said.text == text), "« {text} » manque");
    }
}

#[test]
fn les_memes_feuilles_donnent_les_memes_octets() {
    let scene = network();
    let about = About {
        title: "Siège",
        author: "Équipe",
    };
    let write = || {
        pdf(
            &[sheet(&scene, Paper::A4), sheet(&scene, Paper::A3)],
            about,
            &never,
        )
        .unwrap()
    };
    assert_eq!(write(), write());
}

#[test]
fn une_feuille_par_page_et_le_papier_demande() {
    let scene = network();
    let own = read(
        &[
            sheet(&scene, Paper::A4),
            sheet(&Scene::default(), Paper::A3),
            Sheet::legend(Paper::A4, &legend(), Some(&block())),
        ],
        About::default(),
    );
    let sides: Vec<[i64; 2]> = own
        .pages()
        .iter()
        .map(|page| {
            let media = page.get("MediaBox").list();
            [2, 3].map(|side| (media[side].number() / 72.0 * 25.4).round() as i64)
        })
        .collect();
    assert_eq!(sides, [[297, 210], [420, 297], [297, 210]]);
    // Un plan vide laisse sa place blanche, mais son cartouche est là.
    let texts = own.texts(own.pages()[1]);
    assert!(texts.iter().any(|said| said.text == "Réseau du siège"));
    assert!(!texts.iter().any(|said| said.text == NAMES[0]));
}

/// Un dessin qui revient, ou que deux feuilles montrent, n'est écrit qu'une fois.
#[test]
fn un_dessin_ne_s_ecrit_qu_une_fois() {
    let kind = &kyf_catalog::all()[0].key;
    let scene = |count: usize| Scene {
        items: (0..count)
            .map(|rank| icon(kind, Point::new(90.0 * rank as f64, 0.0)))
            .chain([name("SW", Point::default())])
            .collect(),
        ..Scene::default()
    };
    let forms = |sheets: &[Sheet]| {
        let own = read(sheets, About::default());
        let all = own.objects.iter();
        all.filter(|(value, _)| *value.get("Subtype") == super::reader::Value::Name("Form".into()))
            .count()
    };
    let one = forms(&[sheet(&scene(1), Paper::A4)]);
    assert!(one > 0);
    assert_eq!(
        forms(&[sheet(&scene(40), Paper::A4), sheet(&scene(9), Paper::A3)]),
        one
    );
}

/// Ni script, ni lien, ni action, ni pièce jointe ; ni date, ni programme, ni chemin. Le fichier ne dit que son titre et son auteur.
#[test]
fn le_fichier_ne_dit_et_ne_fait_rien_de_plus() {
    let sheets = [sheet(&network(), Paper::A4)];
    let own = read(
        &sheets,
        About {
            title: "Réseau → siège",
            author: "Équipe",
        },
    );
    let about = own.about();
    assert_eq!(about.keys().collect::<Vec<_>>(), ["Author", "Title"]);
    assert_eq!(about["Title"], "Réseau → siège");
    assert_eq!(about["Author"], "Équipe");
    let bytes = pdf(&sheets, About::default(), &never).unwrap();
    let own = Reader::open(&bytes);
    assert_eq!(own.trailer.table().len(), 2, "ni « Info », ni « ID »");
    let text = String::from_utf8_lossy(&own.everything()).into_owned();
    for word in [
        "JavaScript",
        "\"JS\"",
        "\"AA\"",
        "OpenAction",
        "Annot",
        "\"URI\"",
        "Launch",
        "Embedded",
        "Filespec",
        "AcroForm",
        "Producer",
        "Creator",
        "CreationDate",
        "ModDate",
        "Metadata",
        "kyf",
        "PieceInfo",
        "Names",
    ] {
        assert!(!text.contains(word), "« {word} »");
    }
}

/// La police jointe n'a que les signes de la feuille, et se lit.
#[test]
fn la_police_n_a_que_les_signes_employes() {
    use skrifa::{FontRef, MetadataProvider, raw::TableProvider};
    let scene = Scene {
        items: vec![name("aéa", Point::default())],
        ..Scene::default()
    };
    let plan = Picture::new(&scene, Theme::Light, Ground::Nothing);
    let sheet = Sheet::plan(Blank::of(Paper::A4, plan.as_ref()), plan.as_ref(), None, None);
    let own = read(&[sheet], About::default());
    let fonts: Vec<&[u8]> = own
        .objects
        .iter()
        .filter(|(value, _)| value.get("Length1") != &super::reader::Value::Null)
        .map(|(_, stream)| &**stream)
        .collect();
    assert_eq!(fonts.len(), 1);
    let font = FontRef::new(fonts[0]).unwrap();
    // Le signe absent, « a », « é », et ce dont « é » est fait.
    assert!((3..=5).contains(&font.maxp().unwrap().num_glyphs()));
    assert!(font.name().is_err() && font.cmap().is_err());
    assert_eq!(
        font.outline_glyphs().iter().count(),
        usize::from(font.maxp().unwrap().num_glyphs())
    );
    assert!(fonts[0].len() < 20_000, "{}", fonts[0].len());
}

#[test]
fn on_peut_l_arreter_entre_deux_feuilles() {
    let sheets = vec![sheet(&network(), Paper::A4); 3];
    let asked = Cell::new(0);
    let stops = || {
        asked.set(asked.get() + 1);
        asked.get() > 2
    };
    assert!(matches!(
        pdf(&sheets, About::default(), &stops),
        Err(RenderError::Stopped)
    ));
    assert_eq!(asked.get(), 3);
}

/// Des schémas inventés, tirés au hasard mais toujours les mêmes : le fichier se lit, et son texte est celui qui est dessiné.
#[test]
fn au_hasard_le_fichier_se_lit_et_dit_ce_qui_est_dessine() {
    let mut seed = 0x9e37_79b9_u64;
    let mut draw = |most: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % most
    };
    let letters: Vec<char> = "aàâbcçdeéèêfghiïjklmnoôœpqrstuùvwxyzÉÀŒ0123456789 -_/.:<>&\"'()[]\\%→«»ΩЖ交ffi"
        .chars()
        .collect();
    for round in 0..60 {
        let mut items = Vec::new();
        for _ in 0..=draw(12) {
            let at = Point::new(draw(1_500) as f64 - 700.0, draw(1_500) as f64 - 300.0);
            let size = 1 + draw(if round % 9 == 0 { 300 } else { 24 });
            let text: String = (0..size).map(|_| letters[draw(letters.len())]).collect();
            items.push(match draw(4) {
                0 => icon(kyf_catalog::all()[draw(kyf_catalog::all().len())].key, at),
                1 => tag(&text, at, draw(2) == 0),
                2 => cable(
                    at,
                    Point::new(at.x + 40.0, at.y + draw(300) as f64),
                    Token::Wan,
                    None,
                ),
                _ => name(&text, at),
            });
        }
        let paper = if draw(2) == 0 { Paper::A4 } else { Paper::A3 };
        let sheet = sheet(
            &Scene {
                items,
                ..Scene::default()
            },
            paper,
        );
        let own = read(std::slice::from_ref(&sheet), About::default());
        same_texts(&sheet, &own.texts(own.pages()[0]));
    }
}

/// Le titre et l'auteur se lisent dans les propriétés comme sur la feuille : aucun signe n'y retourne un texte, aucun n'y est caché.
#[test]
fn les_proprietes_n_ont_aucun_signe_cache() {
    let sheets = [sheet(&network(), Paper::A4)];
    let own = read(
        &sheets,
        About {
            title: "plan\u{202e}fdp.exe\u{7}\u{2066}",
            author: "a\u{0}b\tc\u{9f}",
        },
    );
    let about = own.about();
    assert_eq!((&*about["Title"], &*about["Author"]), ("planfdp.exe", "a b c"));
    // Rien d'autre que ces signes : la propriété n'existe pas.
    let about = About {
        title: "\u{202e}\u{1}",
        author: " ",
    };
    assert!(read(&sheets, about).about().is_empty());
}

/// Combien de dessins ce fichier tient à part.
fn forms(own: &Reader) -> usize {
    let is_form =
        |value: &super::reader::Value| *value.get("Subtype") == super::reader::Value::Name("Form".into());
    own.objects.iter().filter(|(value, _)| is_form(value)).count()
}

/// Cette couleur du plan, comme le fichier l'écrit.
fn ink(color: kyf_scene::theme::Rgb) -> String {
    color
        .map(|part| Number(f64::from(part) / 255.0).to_string())
        .join(" ")
}

/// Hors service, un équipement s'imprime pâle, et chaque statut a son signe : hors du VLAN suivi, le signe pâlit aussi.
#[test]
fn les_statuts_s_impriment_comme_sur_le_plan() {
    let light = |token| Theme::Light.color(token);
    let marked = |sign: Option<Sign>, x: f64| {
        let mut own = icon("serveur", Point::new(x, 0.0));
        if let Shape::Icon { rect, mark, .. } = &mut own.shape {
            *mark = sign.map(|sign| sign::Mark { sign, body: *rect });
        }
        own
    };
    let printed = |mut items: Vec<Item>, pale: &[bool]| {
        // Un groupe sans aucun texte s'écrirait lui aussi à part, et fausserait le compte.
        items.push(name("SW", Point::new(100.0, 80.0)));
        let scene = Scene {
            items,
            ..Scene::default()
        };
        let plan = Picture::new(&scene, Theme::Light, Ground::Nothing)
            .unwrap()
            .paling(pale);
        let sheet = Sheet::plan(Blank::of(Paper::A4, Some(&plan)), Some(&plan), None, None);
        let own = read(&[sheet], About::default());
        let text = String::from_utf8_lossy(&own.everything()).into_owned();
        (forms(&own), text)
    };
    let (plain, text) = printed(vec![marked(None, 0.0), marked(None, 200.0)], &[]);
    let (warning, alert) = (ink(light(Token::Warning)), ink(light(Token::Alert)));
    assert!(!text.contains(&alert) && !text.contains(&warning));
    // Le même dessin que les autres, et sa pastille.
    let (repaired, text) = printed(
        vec![marked(None, 0.0), marked(Some(Sign::Maintenance), 200.0)],
        &[],
    );
    assert_eq!(repaired, plain);
    assert!(text.contains(&warning));
    let (down, text) = printed(vec![marked(None, 0.0), marked(Some(Sign::Down), 200.0)], &[]);
    assert!(down > plain, "le dessin pâle n'est pas celui des autres");
    assert!(text.contains(&alert));
    let two = || vec![marked(Some(Sign::Down), 0.0), marked(Some(Sign::Down), 200.0)];
    // En clair, les deux pâleurs du dessin sont la même : seul le signe les distingue.
    let (_, text) = printed(two(), &[false, true]);
    let paler = kyf_scene::pale::mix(
        Theme::Light,
        light(Token::Alert),
        kyf_scene::pale::name(Theme::Light),
    );
    assert!(text.contains(&alert) && text.contains(&ink(paler)));
    // Prévu : des tirets tout autour, sans pastille.
    let (_, text) = printed(vec![marked(Some(Sign::Planned), 0.0)], &[]);
    assert!(!text.contains(&alert) && !text.contains(&warning));
    let count = |text: &str| text.matches(" l ").count();
    assert!(count(&text) > count(&printed(vec![marked(None, 0.0)], &[]).1) + 20);
    // Dans la légende, les mêmes signes.
    let entries = |signs: &[Sign]| {
        let all = signs.iter().map(|sign| Entry {
            mark: Mark::Status(*sign),
            text: "un statut".into(),
        });
        let own = read(
            &[Sheet::legend(Paper::A4, &[all.collect()], None)],
            About::default(),
        );
        String::from_utf8_lossy(&own.everything()).into_owned()
    };
    let all = entries(&Sign::ALL);
    assert!(all.contains(&alert) && all.contains(&warning));
    let planned = entries(&[Sign::Planned]);
    assert!(!planned.contains(&alert) && !planned.contains(&warning) && count(&planned) > 10);
}
