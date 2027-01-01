use super::*;
use crate::Ground;

fn plan(width: f64, height: f64) -> Scene {
    let stroke = Stroke {
        token: Token::Fiber,
        width: (width.max(height) / 300.0).max(2.0),
        dash: None,
    };
    let path = Path::line(&[Point::default(), Point::new(width, height)]);
    Scene {
        items: path
            .map(|path| Item::path("a".into(), path, stroke))
            .into_iter()
            .collect(),
    }
}

fn block(title: &str) -> Block {
    Block {
        title: title.into(),
        rank: "1 / 1".into(),
        page: "Page".into(),
        date: "01/01/2027".into(),
        author: String::new(),
    }
}

fn entries(count: usize) -> Vec<Vec<Entry>> {
    let all = (0..count).map(|rank| Entry {
        mark: Mark::Label(format!("U {rank}"), None),
        text: format!("VLAN {rank}, Service {rank}"),
    });
    vec![all.collect()]
}

fn made(scene: &Scene, has_band: bool) -> (Blank, Sheet) {
    let plan = Picture::new(scene, Theme::Light, Ground::Nothing);
    let blank = Blank::of(Paper::A4, plan.as_ref());
    let block = block("Siège");
    (
        blank,
        Sheet::plan(blank, plan.as_ref(), has_band.then_some(&block), None),
    )
}

#[test]
fn le_sens_suit_le_plan() {
    assert!(made(&plan(300.0, 200.0), true).0.is_wide);
    assert!(made(&plan(200.0, 200.0), true).0.is_wide);
    assert!(!made(&plan(200.0, 300.0), true).0.is_wide);
    assert!(made(&Scene::default(), true).0.is_wide);
}

/// Un petit plan ne s'agrandit pas au-delà de 150 %, et un grand ne passe jamais sous la bande ni dans la marge.
#[test]
fn le_plan_tient_au_dessus_de_la_bande() {
    for (width, height) in [
        (60.0, 20.0),
        (900.0, 30.0),
        (30.0, 900.0),
        (9_000.0, 7_000.0),
        (2_000.0, 1_999.0),
    ] {
        for has_band in [true, false] {
            let (_, sheet) = made(&plan(width, height), has_band);
            let (wide, tall) = sheet.size();
            assert!(sheet.scale.unwrap() <= MOST);
            let ink = Ink::pixels(&sheet.ink().unwrap(), 1.0, &|| false).unwrap();
            let band = if has_band { BAND } else { 0.0 };
            let edge = |x: u32, y: u32| {
                let (x, y) = (f64::from(x), f64::from(y));
                x < MARGIN - 2.0
                    || x > wide - MARGIN + 2.0
                    || y < MARGIN - 2.0
                    || y > tall - MARGIN - band + 2.0
            };
            let mut seen = 0;
            for y in 0..ink.size.1 {
                for x in 0..ink.size.0 {
                    let at = ((y * ink.size.0 + x) * 4) as usize;
                    let is_plan = ink.values[at] > ink.values[at + 2].saturating_add(40);
                    if is_plan {
                        seen += 1;
                        assert!(!edge(x, y), "{x} {y} pour {width} × {height}");
                    }
                }
            }
            assert!(seen > 0);
        }
    }
}

#[test]
fn la_taille_imprimee_d_un_nom_se_dit_en_points() {
    let (_, sheet) = made(&plan(100.0, 50.0), true);
    assert!((sheet.name_size().unwrap() - 13.0 * 1.5 * 0.75).abs() < 1e-6);
    assert_eq!(made(&Scene::default(), true).1.name_size(), None);
}

#[test]
fn un_titre_long_passe_sur_deux_lignes_puis_se_coupe() {
    let room = 300.0;
    let lines = |text: &str| wrapped(text, Face::Strong, TITLE, room);
    assert_eq!(lines("Réseau du siège"), ["Réseau du siège"]);
    let two = lines("Réseau du siège et de ses trois agences de la région");
    assert_eq!(
        two.join(" "),
        "Réseau du siège et de ses trois agences de la région"
    );
    assert_eq!(two.len(), 2);
    for text in [
        "mot ".repeat(60),
        "é".repeat(200),
        format!("court {}", "x".repeat(200)),
    ] {
        let two = lines(&text);
        assert_eq!(two.len(), 2);
        assert!(two[1].ends_with('…') && !two[0].is_empty());
        assert!(
            two.iter()
                .all(|line| width(Face::Strong, line) * TITLE <= room + 0.01)
        );
    }
    assert_eq!(lines(""), [""]);
}

/// Une légende qui ne tient pas à côté du cartouche prend ses propres feuilles, sans perdre une ligne.
#[test]
fn une_longue_legende_prend_ses_feuilles() {
    let blank = Blank {
        paper: Paper::A4,
        is_wide: true,
    };
    assert!(blank.holds(&entries(5), true));
    // Debout, la place manque pour trois colonnes : les sortes se suivent alors dans une seule.
    let narrow = Blank {
        is_wide: false,
        ..blank
    };
    let few = [entries(1), entries(2), entries(1)].concat();
    assert_eq!(narrow.beside(&few, true).unwrap().len(), 1);
    assert_eq!(blank.beside(&few, true).unwrap().len(), 3);
    assert!(!narrow.holds(&entries(15), true));
    assert!(!blank.holds(&entries(40), true));
    for count in [40, 300, 2_000] {
        let sheets = Sheet::legends(Paper::A4, &entries(count), true);
        let found: usize = sheets.iter().flatten().map(Vec::len).sum();
        assert_eq!(found, count);
        assert_eq!(sheets.len() > 1, count > 100, "{count} sur {}", sheets.len());
        for own in &sheets {
            let columns = columns(own, usize::MAX);
            assert!(across(&columns) <= blank.size().0 - 2.0 * MARGIN);
        }
    }
    assert!(Sheet::legends(Paper::A4, &[], true).is_empty());
}

#[test]
fn sans_auteur_la_date_prend_sa_case() {
    let svg = |author: &str| {
        let block = Block {
            author: author.into(),
            ..block("Siège")
        };
        Sheet::plan(
            Blank {
                paper: Paper::A4,
                is_wide: true,
            },
            None,
            Some(&block),
            None,
        )
        .svg
    };
    assert!(!svg("").contains("Auteur"));
    let with = svg("A & <B>");
    assert!(with.contains("Auteur") && with.contains("A &amp; &lt;B>") || with.contains("A &amp; &lt;B&gt;"));
    assert_eq!(
        with.matches("<path").count(),
        svg("").matches("<path").count() + 1
    );
}
