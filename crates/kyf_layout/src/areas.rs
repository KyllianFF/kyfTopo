//! Les zones : leur cadre derrière tout, et la place de leur titre.
//!
//! Un titre ne cache jamais un nom ni un équipement : s'il en touchait un dans son coin, il est au-dessus du cadre. Deux titres ne se
//! touchent pas non plus : celui de la plus petite zone attend alors que l'on s'approche.

use crate::grid::Grid;
use crate::placement::{Labels, STEPS};
use kyf_model::{Area, AreaKind, AreaShape, Document};
use kyf_scene::area::{AreaFrame, AreaTitle};
use kyf_scene::label::Label;
use kyf_scene::{Item, MAX_ZOOM, NAMES_FROM, Point, Rect, Token};
use std::sync::Arc;

/// Cases par côté de la grille des titres, au plus.
const CELLS: f64 = 256.0;

/// La couleur d'une zone : la sienne, ramenée à une des sept teintes, ou celle de sa sorte.
pub fn area_token(area: &Area) -> Token {
    match area.color.map(crate::labels::tint) {
        // La prune n'est pas proposée pour une zone : trop près de ce qui est choisi.
        Some(Token::VlanPlum) => Token::VlanViolet,
        Some(token) => token,
        None => kind_token(area.kind),
    }
}

/// La couleur de départ d'une sorte.
pub fn kind_token(kind: AreaKind) -> Token {
    match kind {
        AreaKind::Zone => Token::VlanGreen,
        AreaKind::Site | AreaKind::Group => Token::VlanGray,
        AreaKind::Building => Token::VlanBlue,
        AreaKind::Room => Token::VlanViolet,
    }
}

/// Le cadre d'une zone.
pub fn area_frame(area: &Area) -> AreaFrame {
    let (width, height) = (area.size.width / 2.0, area.size.height / 2.0);
    let corner = |side: f64| Point::new(area.position.x + side * width, area.position.y + side * height);
    AreaFrame {
        rect: Rect::from_points(corner(-1.0), corner(1.0)),
        rounded: area.shape == AreaShape::Rounded,
        token: area_token(area),
    }
}

/// Les cadres, puis les titres. Chacun des premiers est sous tout le reste, et la plus grande zone sous les autres.
pub(crate) fn draw(document: &Document, labels: &mut Labels) -> (Vec<Item>, Vec<Item>) {
    let areas = document.areas();
    let mut order: Vec<(usize, AreaFrame)> = areas.iter().map(area_frame).enumerate().collect();
    let surface = |frame: &AreaFrame| frame.rect.width() * frame.rect.height();
    order.sort_by(|(a, one), (b, other)| surface(other).total_cmp(&surface(one)).then(a.cmp(b)));
    let Some(all) = order
        .iter()
        .map(|(_, frame)| frame.rect)
        .reduce(|all, one| all.union(&one))
    else {
        return (Vec::new(), Vec::new());
    };
    let grounds = order.iter().map(|(_, frame)| (frame.rect, frame.token)).collect();
    labels.lies_on(Grounds::new(grounds, &all));
    let mut others = Grid::new(&all, CELLS);
    let mut placed: Vec<AreaTitle> = Vec::new();
    let (mut frames, mut titles) = (Vec::new(), Vec::new());
    for (drawn, (rank, frame)) in order.iter().enumerate() {
        let Some(area) = areas.get(*rank) else { continue };
        let object: Arc<str> = Arc::from(area.id.as_str());
        frames.push(Item::area(Arc::clone(&object), *frame));
        if area.name.is_empty() && !area.locked {
            continue;
        }
        let mut title = AreaTitle {
            corner: frame.corner(),
            ..AreaTitle::new(frame.rect, &area.name, frame.token, area.locked)
        };
        place(&mut title, labels, &mut others, &placed);
        let under = |inside: bool| -> Arc<[Token]> {
            let is_far = title.is_inside(title.from);
            let zoom = match inside {
                true => title.inside_from,
                false if is_far => title.inside_until,
                false => title.from,
            };
            let middle = title.zone(zoom.clamp(NAMES_FROM, 1.0), inside).center();
            let larger = order[..=drawn]
                .iter()
                .filter(|(_, frame)| frame.rect.contains(middle));
            larger.map(|(_, frame)| frame.token).collect()
        };
        (title.inside, title.above) = (under(true), under(false));
        others.add(&title.reach());
        placed.push(title.clone());
        if title.from.is_finite() {
            titles.push(Item::title(object, title));
        }
    }
    (frames, titles)
}

/// Choisit les zooms où ce titre s'écrit, et ceux où il est dans le cadre : une seule suite de zooms, la plus longue où il ne cache
/// rien, et de préférence celle qui contient la taille ordinaire. Ailleurs il est au-dessus du cadre, et ce qui s'y écrit passe devant lui.
fn place(title: &mut AreaTitle, labels: &mut Labels, others: &mut Grid, placed: &[AreaTitle]) {
    // Jusqu'au zoom suivant.
    let span = |title: &AreaTitle, zoom: f64, inside: bool| {
        let next = STEPS.into_iter().find(|step| *step > zoom);
        title.span(zoom, next.unwrap_or(MAX_ZOOM), inside)
    };
    let mut on_title = |zone: &Rect, zoom: f64| {
        let mut hit = false;
        others.visit(zone, |rank| {
            let shown = placed.get(rank).filter(|other| zoom >= other.from);
            hit = shown.is_some_and(|other| span(other, zoom, other.is_inside(zoom)).intersects(zone));
            !hit
        });
        hit
    };
    let fits = STEPS.map(|zoom| {
        let zone = span(title, zoom, true);
        !labels.hides(&zone, zoom) && !on_title(&zone, zoom)
    });
    // Les suites de zooms où il tient dans le cadre : le premier, puis celui d'après le dernier.
    let mut best = (STEPS.len(), STEPS.len());
    let mut start = 0;
    for end in 0..=STEPS.len() {
        if fits.get(end) == Some(&true) {
            continue;
        }
        let worth = |(start, end): (usize, usize)| {
            let usual = STEPS.get(start..end).is_some_and(|own| own.contains(&1.0));
            (usual, end - start)
        };
        if worth((start, end)) > worth(best) {
            best = (start, end);
        }
        start = end + 1;
    }
    let at = |rank: usize| STEPS.get(rank).copied().unwrap_or(f64::INFINITY);
    (title.inside_from, title.inside_until) = (at(best.0), at(best.1));
    title.from = f64::INFINITY;
    for zoom in STEPS.into_iter().rev() {
        if !title.is_inside(zoom) && on_title(&span(title, zoom, false), zoom) {
            break;
        }
        title.from = zoom;
    }
}

/// Ce que les zones font sous les textes : le fond d'un nom est celui de la zone où il est, et non une tache de la couleur du plan.
#[derive(Default)]
pub(crate) struct Grounds {
    /// De la plus grande à la plus petite.
    frames: Vec<(Rect, Token)>,
    grid: Option<Grid>,
}

impl Grounds {
    fn new(frames: Vec<(Rect, Token)>, all: &Rect) -> Self {
        let mut grid = Grid::new(all, CELLS);
        frames.iter().for_each(|(frame, _)| grid.add(frame));
        Self {
            frames,
            grid: Some(grid),
        }
    }

    /// Les couleurs des zones sous le milieu de cette étiquette.
    pub(crate) fn under(&mut self, label: &Label) -> Arc<[Token]> {
        let Some(grid) = &mut self.grid else {
            return Arc::default();
        };
        let middle = label.area(label.from.max(NAMES_FROM)).center();
        let mut under = Vec::new();
        grid.visit(&Rect::square(middle, 0.0), |rank| {
            let frame = self.frames.get(rank);
            under.extend(frame.filter(|(frame, _)| frame.contains(middle)).map(|_| rank));
            true
        });
        under.sort_unstable();
        under.dedup();
        let token = |rank: usize| self.frames.get(rank).map(|(_, token)| *token);
        under.into_iter().filter_map(token).collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Texts, layout};
    use kyf_model::{Area, AreaKind, Color, Device, Document, Extent, ObjectId, Position};
    use kyf_scene::area::AreaTitle;
    use kyf_scene::{Item, Scene, Shape, Token, View};
    use std::sync::Arc;

    fn area(id: &str, name: &str, [left, top, width, height]: [f64; 4]) -> Area {
        let position = Position {
            x: left + width / 2.0,
            y: top + height / 2.0,
        };
        Area {
            name: name.to_owned(),
            ..Area::new(ObjectId::new(id), position, Extent { width, height })
        }
    }

    fn device(id: &str, x: f64, y: f64) -> Device {
        Device::new(ObjectId::new(id), Arc::from("switch"), id, Position { x, y })
    }

    fn scene(devices: Vec<Device>, areas: Vec<Area>) -> Scene {
        let document = Document::new("", devices, Vec::new()).unwrap();
        let document = document.with_areas(areas).unwrap();
        layout(&document).write(&document, &Texts::of(&document)).scene
    }

    fn title<'a>(scene: &'a Scene, id: &str) -> &'a AreaTitle {
        let own = scene.items.iter().filter(|item| *item.object == *id);
        let mut titles = own.filter_map(|item| match &item.shape {
            Shape::Title(title) => Some(&**title),
            _ => None,
        });
        titles.next().unwrap()
    }

    #[test]
    fn les_cadres_sont_derriere_et_le_plus_grand_sous_les_autres() {
        let areas = vec![
            area("salle", "Salle", [20.0, 60.0, 200.0, 200.0]),
            area("site", "Site", [0.0, 0.0, 600.0, 400.0]),
        ];
        let scene = scene(vec![device("SW", 120.0, 160.0)], areas);
        let order: Vec<(&str, u8)> = scene
            .items
            .iter()
            .map(|item| {
                let kind = match item.shape {
                    Shape::Area(_) => 0,
                    Shape::Title(_) => 1,
                    Shape::Icon { .. } => 2,
                    _ => 3,
                };
                (&*item.object, kind)
            })
            .collect();
        let expected = [("site", 0), ("salle", 0), ("site", 1), ("salle", 1), ("SW", 2)];
        assert_eq!(order[..5], expected);
        assert!(order[5..].iter().all(|(_, kind)| *kind == 3));
    }

    #[test]
    fn un_titre_ne_cache_ni_un_nom_ni_un_equipement() {
        // L'équipement est dans le coin : le titre passe au-dessus.
        let areas = vec![area("z", "Salle serveurs", [0.0, 0.0, 300.0, 200.0])];
        let crowded = scene(vec![device("SW-Core", 40.0, 30.0)], areas.clone());
        assert!(!title(&crowded, "z").is_inside(1.0));
        // Plus bas, il ne gêne rien.
        let free = scene(vec![device("SW-Core", 40.0, 120.0)], areas);
        assert_eq!(title(&free, "z").inside_from, 0.34);
        // Ce qu'occupe un dessin, sans le vide autour.
        let bodies =
            [(40.0, 30.0), (40.0, 120.0)].map(|(x, y)| crate::body::Body::new(&device("", x, y)).extent);
        for (scene, body) in [&crowded, &free].into_iter().zip(bodies) {
            for zoom in [0.34, 0.4, 0.5, 0.55, 0.7, 0.85, 1.0, 1.3, 1.5, 2.0, 3.0, 4.0] {
                let view = View {
                    zoom,
                    ..View::default()
                };
                let Some(own) = view.title(title(scene, "z"), true) else {
                    continue;
                };
                assert!(!view.rect_to_screen(&body).intersects(&own.place), "{zoom}");
                let hides = |item: &&Item| {
                    matches!(item.shape, Shape::Label(_))
                        && item
                            .on_screen(&view)
                            .is_some_and(|place| place.intersects(&own.place))
                };
                assert_eq!(scene.items.iter().find(hides), None, "{zoom}");
            }
        }
    }

    /// Un nom écrit dans une zone a le fond de toutes celles qui sont sous lui, et celui du plan ailleurs.
    #[test]
    fn un_nom_a_le_fond_de_sa_zone() {
        let areas = vec![
            area("salle", "Salle", [0.0, 0.0, 480.0, 300.0]),
            area("baie", "Baie", [20.0, 60.0, 250.0, 200.0]),
        ];
        let devices = vec![
            device("SW-Dans", 140.0, 160.0),
            device("SW-Bord", 340.0, 160.0),
            device("SW-Dehors", 700.0, 160.0),
        ];
        let scene = scene(devices, areas);
        let ground = |id: &str| {
            let mut labels = scene.items.iter().filter(|item| &*item.object == id);
            labels.find_map(|item| match &item.shape {
                Shape::Label(label) => Some(label.ground.len()),
                _ => None,
            })
        };
        assert_eq!(
            ["SW-Dans", "SW-Bord", "SW-Dehors"].map(ground),
            [Some(2), Some(1), Some(0)]
        );
    }

    #[test]
    fn deux_titres_ne_se_touchent_jamais() {
        // Trois zones presque l'une sur l'autre, et une dans un coin.
        let areas = vec![
            area("a", "Bâtiment principal", [0.0, 0.0, 400.0, 300.0]),
            area("b", "Salle serveurs", [4.0, 4.0, 380.0, 280.0]),
            area("c", "DMZ", [8.0, 8.0, 360.0, 260.0]),
            area("d", "Baie 1", [24.0, 40.0, 120.0, 90.0]),
        ];
        let scene = scene(Vec::new(), areas);
        for step in 34..400 {
            let view = View {
                zoom: f64::from(step) / 100.0,
                ..View::default()
            };
            let places = scene
                .items
                .iter()
                .filter(|item| matches!(item.shape, Shape::Title(_)));
            let places: Vec<_> = places.filter_map(|item| item.on_screen(&view)).collect();
            assert!(!places.is_empty());
            for (rank, one) in places.iter().enumerate() {
                assert!(
                    !places[..rank].iter().any(|other| other.intersects(one)),
                    "{step}"
                );
            }
        }
        // Le fond d'un titre est celui de toutes les zones qui sont sous lui.
        assert_eq!(title(&scene, "d").inside.len(), 4);
    }

    #[test]
    fn la_sorte_donne_la_couleur_et_la_zone_peut_en_choisir_une_autre() {
        let mut area = area("z", "", [0.0; 4]);
        for (kind, token) in [
            (AreaKind::Site, Token::VlanGray),
            (AreaKind::Building, Token::VlanBlue),
            (AreaKind::Room, Token::VlanViolet),
            (AreaKind::Zone, Token::VlanGreen),
            (AreaKind::Group, Token::VlanGray),
        ] {
            area.kind = kind;
            assert_eq!(super::area_token(&area), token);
        }
        area.color = Color::parse("#c0392b");
        assert_eq!(super::area_token(&area), Token::VlanRed);
        area.color = Color::parse("#ff69b4");
        assert_eq!(super::area_token(&area), Token::VlanViolet);
    }

    /// 5 000 zones imbriquées ou côte à côte se placent sans que le temps s'envole.
    #[test]
    fn cinq_mille_zones_se_placent_vite() {
        let areas = (0..5_000).map(|rank| {
            let (column, row) = (f64::from(rank % 50), f64::from(rank / 50));
            let wide = if rank % 7 == 0 { 9_000.0 } else { 260.0 };
            area(
                &format!("z{rank}"),
                "Salle serveurs",
                [column * 300.0, row * 220.0, wide, 180.0],
            )
        });
        let start = std::time::Instant::now();
        let scene = scene(Vec::new(), areas.collect());
        assert!(scene.items.len() > 5_000);
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
        println!("{:?}", start.elapsed());
    }
}
