//! « Voisinage » dans la fenêtre : à côté de chaque voisin, combien de ses câbles sont cachés, et ce que le lecteur d'écran dit en y entrant
//! et en en sortant.
//!
//! Comme les numéros de la Revue, ces nombres se peignent par-dessus le plan : ni la scène, ni un export, ni le fichier ne les ont.

use crate::review::{Board, Hides, on_window};
use crate::theme::{Palette, strong};
use crate::widgets::announce;
use eframe::egui::{
    Context, CursorIcon, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use kyf_app::files::Work;
use kyf_app::model::{ObjectId, one_line};
use kyf_app::neighbours::texts;
use kyf_app::plan::{Plan, Version};
use kyf_app::session::Session;
use kyf_scene::{NAMES_FROM, Point, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const TEXT: f32 = 12.0;
/// La hauteur d'un nombre, et ce qui l'entoure de chaque côté.
const TALL: f32 = 20.0;
const PAD: f32 = 7.0;
/// Entre lui et son équipement.
const AWAY: f32 = 12.0;
const CORNER: u8 = 3;
/// De combien le relief d'un équipement choisi dépasse.
const FRAMED: f32 = 6.0;
/// À partir d'ici, la place cache un texte, ou dépasse du plan libre en cachant quelque chose. Voir [`Board::harm`].
const UNREADABLE: usize = 4;
/// Combien s'en posent au plus : au-delà, le plan ne se lirait plus.
const MOST: usize = 300;

/// Un voisin dont des câbles sont cachés.
struct More {
    device: ObjectId,
    cables: usize,
    /// Par où passent, dans le plan, ceux de ses câbles que l'on voit : le nombre ne se pose pas dessus.
    ways: Vec<Vec<Point>>,
}

/// Les nombres, d'une image à l'autre.
#[derive(Default)]
pub struct Counts {
    /// Ce dont ils dépendent : tant que rien n'en change, ce sont les mêmes.
    of: Option<(Version, Arc<Plan>)>,
    all: Vec<More>,
    places: Vec<Rect>,
    /// La petite barre de l'équipement choisi et la légende : un nombre ne se pose pas dessous.
    covers: Vec<Rect>,
    /// Ce que le lecteur d'écran sait déjà.
    said: Option<Said>,
    text: String,
}

/// Où l'on était à la dernière image : ce schéma, cette page, et l'équipement du centre.
#[derive(PartialEq)]
struct Said {
    work: Option<Work>,
    page: u32,
    centre: Option<ObjectId>,
}

impl Counts {
    /// Ce qui s'y touche : le plan n'en prend pas les clics.
    pub fn places(&self) -> &[Rect] {
        &self.places
    }

    /// La petite barre et la légende se posent après les nombres. Si l'une vient de bouger, ils s'en écartent à l'image suivante.
    pub fn clear_of(&mut self, ctx: &Context, covers: Vec<Rect>) {
        if self.covers != covers {
            self.covers = covers;
            if !self.all.is_empty() {
                ctx.request_repaint();
            }
        }
    }

    /// Dit que l'on entre dans un voisinage, que l'on passe à un autre, et que l'on voit de nouveau tout le plan. À appeler à chaque image.
    pub fn say(&mut self, ui: &Ui, work: Option<Work>, session: &Session) {
        let near = session.neighbours();
        let now = Said {
            work,
            page: session.page_mark(),
            centre: near.map(|near| near.centre.clone()),
        };
        if self.said.as_ref() != Some(&now) {
            let stays = |before: &Said| before.work == now.work && before.page == now.page;
            let left = self
                .said
                .as_ref()
                .is_some_and(|before| stays(before) && before.centre.is_some());
            self.text = match near {
                Some(near) => near.spoken(),
                None if left => texts::LEFT.to_owned(),
                // Une autre page, ou un autre schéma, se dit déjà.
                None => String::new(),
            };
            self.said = Some(now);
        }
        announce(ui, "Voisinage", ui.max_rect().min, &self.text);
    }

    fn suit(&mut self, session: &Session) {
        let of = session.near_stamp().map(|stamp| (stamp, session.plan()));
        let Some((stamp, plan)) = of else {
            (self.of, self.all) = (None, Vec::new());
            return;
        };
        let is_same = |(own, known): &(Version, Arc<Plan>)| *own == stamp && Arc::ptr_eq(known, plan);
        if self.of.as_ref().is_some_and(is_same) {
            return;
        }
        self.all = gather(session);
        self.of = Some((stamp, Arc::clone(plan)));
    }

    /// Les pose sur le plan. `free` : ce que les barres en laissent. `is_busy` : une main tient quelque chose, et un clic est pour le
    /// plan. `pans` : le plan glisse, et garde son curseur. `taken` : ce qui est déjà posé dessus. Rend l'équipement dont on vient de
    /// cliquer le nombre.
    pub fn show(
        &mut self,
        ui: &Ui,
        palette: &Palette,
        session: &Session,
        (free, is_busy, pans): (Rect, bool, bool),
        taken: &[Rect],
    ) -> Option<ObjectId> {
        self.suit(session);
        self.places.clear();
        // De loin, aucun nom ne se lit : un nombre non plus.
        if self.all.is_empty() || session.view().zoom < NAMES_FROM {
            return None;
        }
        let whole = ui.max_rect();
        let painter = ui.painter_at(whole);
        let mut board = Board::new(session, whole, free);
        for place in taken.iter().chain(&self.covers) {
            board.add(*place, Hides::Mark);
        }
        let (mut pressed, mut places) = (None, Vec::new());
        for own in &self.all {
            let text = texts::more(own.cables);
            let galley = painter.layout_no_wrap(text, strong(TEXT), palette.ink);
            let size = vec2(galley.size().x + 2.0 * PAD, TALL).ceil();
            let Some(place) = seat(own, size, session, (whole, free), &board) else {
                continue;
            };
            board.add(place, Hides::Mark);
            let id = ui.scope_id().with(("câbles cachés", own.device.as_str()));
            // Pas un arrêt de Tab : au clavier, on choisit le voisin, puis N deux fois.
            let response = (!is_busy).then(|| ui.interact(place, id, Sense::CLICK));
            let is_hot = response.as_ref().is_some_and(|own| own.hovered()) && !pans;
            let (fill, ink) = if is_hot {
                (palette.active, palette.on_active)
            } else {
                (palette.field, palette.ink)
            };
            painter.rect_filled(place, CORNER, fill);
            let edge = Stroke::new(1.0, palette.border);
            painter.rect_stroke(place, CORNER, edge, StrokeKind::Inside);
            let at = place.center() - galley.size() / 2.0;
            painter.galley_with_override_text_color(at, galley, ink);
            let Some(response) = response else { continue };
            let name = session.document().device(&own.device);
            let name = name.map(|own| one_line(&own.name)).unwrap_or_default();
            response.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, texts::spoken_more(&name, own.cables))
            });
            if response.clicked() {
                pressed = Some(own.device.clone());
            }
            if !pans {
                response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(texts::others(own.cables));
            }
            places.push(place);
            if places.len() == MOST {
                break;
            }
        }
        self.places = places;
        pressed
    }
}

/// Les voisins dont des câbles sont cachés, dans l'ordre de la page, et le tracé de ceux que l'on voit.
fn gather(session: &Session) -> Vec<More> {
    let Some(near) = session.neighbours() else {
        return Vec::new();
    };
    let wanted: HashSet<&ObjectId> = near.more.iter().map(|(id, _)| id).collect();
    let mut owners: HashMap<&str, Vec<&ObjectId>> = HashMap::new();
    for link in session.sheet().links() {
        if near.hides(link.id.as_str()) {
            continue;
        }
        let ends = [&link.a.device, &link.b.device].into_iter();
        let ends: Vec<&ObjectId> = ends.filter(|end| wanted.contains(end)).collect();
        if !ends.is_empty() {
            owners.insert(link.id.as_str(), ends);
        }
    }
    let mut ways: HashMap<&ObjectId, Vec<Vec<Point>>> = HashMap::new();
    for item in &session.scene().items {
        if let (Shape::Path { path, .. }, Some(ends)) = (&item.shape, owners.get(&*item.object)) {
            for end in ends {
                ways.entry(end).or_default().push(path.points().collect());
            }
        }
    }
    let more = near.more.iter().map(|(id, cables)| More {
        device: id.clone(),
        cables: *cables,
        ways: ways.remove(id).unwrap_or_default(),
    });
    more.collect()
}

/// Où poser un nombre : à gauche de son équipement, sinon à droite, au-dessus, au-dessous, puis à ses coins. La première place qui ne cache
/// ni texte, ni équipement, ni câble ; à défaut, un peu plus loin ; à défaut encore, celle qui gêne le moins. `None` : son équipement ne se
/// voit pas, ou il ne reste aucune place sans cacher un texte ou sortir du plan. Il suffit d'approcher.
fn seat(
    own: &More,
    size: Vec2,
    session: &Session,
    (whole, free): (Rect, Rect),
    board: &Board,
) -> Option<Rect> {
    let place = session.place(&own.device)?;
    let icon = on_window(whole, place.min, place.max);
    if !icon.intersects(free) {
        return None;
    }
    let by = if session.is_selected(&own.device) {
        FRAMED
    } else {
        0.0
    };
    let icon = icon.expand(by);
    let middle = icon.center() - size / 2.0;
    let around = |away: f32| {
        let (left, right) = (icon.left() - away - size.x, icon.right() + away);
        let (above, under) = (icon.top() - away / 2.0 - size.y, icon.bottom() + away / 2.0);
        [
            (left, middle.y),
            (right, middle.y),
            (middle.x, above),
            (middle.x, under),
            (left, above),
            (right, above),
            (left, under),
            (right, under),
        ]
    };
    let view = session.view();
    let on_screen = |point: &Point| {
        let point = view.to_screen(*point);
        whole.min + vec2(point.x as f32, point.y as f32)
    };
    let ways: Vec<Vec<Pos2>> = own
        .ways
        .iter()
        .map(|way| way.iter().map(on_screen).collect())
        .collect();
    let harm = |place: Rect| {
        let near = place.expand(3.0);
        let crosses = ways
            .iter()
            .any(|way| way.windows(2).any(|ends| crosses(near, ends[0], ends[1])));
        board.harm(near) + usize::from(crosses)
    };
    let seats = [AWAY, 2.5 * AWAY].into_iter().flat_map(around);
    let mut best: Option<(usize, Rect)> = None;
    for (x, y) in seats {
        let place = Rect::from_min_size(pos2(x, y).round(), size);
        let own = harm(place);
        if own < UNREADABLE && best.is_none_or(|(least, _)| own < least) {
            best = Some((own, place));
        }
        if own == 0 {
            break;
        }
    }
    best.map(|(_, place)| place)
}

/// Vrai si ce segment passe dans cette place.
fn crosses(place: Rect, from: Pos2, to: Pos2) -> bool {
    // La part du segment entre les deux bords, sur chaque axe.
    let share = |from: f32, to: f32, low: f32, high: f32| {
        let by = to - from;
        if by == 0.0 {
            let is_between = (low..=high).contains(&from);
            return if is_between { (0.0, 1.0) } else { (1.0, 0.0) };
        }
        let (one, other) = ((low - from) / by, (high - from) / by);
        (one.min(other), one.max(other))
    };
    let across = share(from.x, to.x, place.left(), place.right());
    let down = share(from.y, to.y, place.top(), place.bottom());
    across.0.max(down.0).max(0.0) <= across.1.min(down.1).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_app::samples;
    use kyf_app::session::Insets;

    /// Un nombre sort de ce qui gêne ; quand chaque place cache un texte, il ne se montre pas.
    #[test]
    fn aucune_place_sans_cacher_un_texte() {
        let mut session = Session::new(samples::siege().unwrap());
        session.resize(1200.0, 800.0);
        let floor = session.document().devices().iter();
        let floor = floor
            .filter(|own| own.name == "SW-Etage2")
            .map(|own| own.id.clone());
        session.select_only(floor.collect::<Vec<_>>());
        session.turn_near(Insets::default()).unwrap();
        let own = gather(&session).remove(0);
        let whole = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        let size = vec2(32.0, TALL);
        let mut board = Board::new(&session, whole, whole);
        let place = seat(&own, size, &session, (whole, whole), &board).unwrap();
        board.add(place, Hides::Mark);
        let other = seat(&own, size, &session, (whole, whole), &board).unwrap();
        assert!(!other.intersects(place));
        board.add(whole, Hides::Text);
        assert_eq!(seat(&own, size, &session, (whole, whole), &board), None);
    }

    #[test]
    fn un_segment_traverse_ou_passe_a_cote() {
        let place = Rect::from_min_max(pos2(10.0, 10.0), pos2(20.0, 20.0));
        let all = [
            ((0.0, 15.0), (30.0, 15.0), true),
            ((15.0, 0.0), (15.0, 30.0), true),
            ((12.0, 12.0), (14.0, 14.0), true),
            ((0.0, 0.0), (30.0, 30.0), true),
            ((0.0, 15.0), (9.0, 15.0), false),
            ((0.0, 25.0), (30.0, 25.0), false),
            ((0.0, 18.0), (18.0, 40.0), false),
        ];
        for ((a, b), (c, d), wanted) in all {
            assert_eq!(crosses(place, pos2(a, b), pos2(c, d)), wanted, "{a} {b} {c} {d}");
        }
    }
}
