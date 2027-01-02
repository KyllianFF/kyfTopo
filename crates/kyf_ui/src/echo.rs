//! Le second clic d'un double clic ne répond pas à ce qui vient d'arriver sous lui : une question, un message, l'accueil ou son aperçu,
//! ni à ce que cachait un menu, une liste ou une petite fenêtre qui vient de se fermer.
//!
//! Chaque couche dit ce qu'elle montre par [`shows`], et ce qui bouge dans la sienne par [`refuses`]. Les gestes se trient ici, avant
//! qu'egui ne les donne à personne : un clic perdu n'ôte le clavier à rien.

use eframe::egui::{Context, Event, Id, LayerId, Plugin, PointerButton, Pos2, RawInput, Rect, Vec2, vec2};

/// Le temps et la distance où un second clic est encore le même geste.
const DOUBLE: f64 = 0.5;
const NEAR: f32 = 8.0;
/// La même distance, pour une question ou pour la barre de titre : deux touches du doigt s'écartent plus.
const WIDE: f32 = 20.0;

/// Ce qu'un geste mal placé peut coûter.
#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    /// Rien : un message, l'accueil, son aperçu.
    #[default]
    Message,
    /// Une question ou une fenêtre qui ne fait rien perdre.
    Question,
    /// Une question dont une réponse fait perdre quelque chose, ou l'expose.
    Discards,
}

/// Ce que montre une couche.
#[derive(Clone, Copy, Default)]
struct Shown {
    what: Option<Id>,
    /// L'image où cela est arrivé.
    came: u64,
    /// L'heure de la suivante : personne ne l'a lu avant.
    since: Option<f64>,
    kind: Kind,
}

impl Shown {
    /// Vrai à l'image où cela arrive.
    fn just_came(&self) -> bool {
        self.what.is_some() && self.since.is_none()
    }

    /// Vrai pour une question que personne n'a encore eu le temps de lire.
    fn is_unread(&self, now: f64) -> bool {
        self.kind != Kind::Message
            && self.what.is_some()
            && self.since.is_none_or(|since| now - since < DOUBLE)
    }
}

/// Dit ce que montre cette couche. Autre chose qu'à l'image d'avant : un geste commencé avant ne s'y termine pas. Aucun : elle ne se
/// protège pas.
pub fn shows(ctx: &Context, layer: Id, what: Option<Id>) {
    set(ctx, layer, what, Kind::Message);
}

/// De même pour la question. Elle peut tarder : un appui proche du dernier attend aussi qu'elle ait pu se lire. `discards` : une réponse
/// fait perdre quelque chose, ou l'expose ; alors aucun appui ne passe avant, où qu'il tombe.
pub fn asks(ctx: &Context, layer: Id, what: Option<Id>, discards: bool) {
    let kind = if discards { Kind::Discards } else { Kind::Question };
    ctx.data_mut(|data| data.insert_temp(posed(), layer));
    if set(ctx, layer, what, kind).just_came() {
        // Le temps de la lire se compte dès l'image suivante : elle vient tout de suite, même si rien ne bouge.
        ctx.request_repaint();
    }
}

fn set(ctx: &Context, layer: Id, what: Option<Id>, kind: Kind) -> Shown {
    let (now, frame) = (ctx.input(|input| input.time), ctx.cumulative_frame_nr());
    let mut shown = shown(ctx, layer);
    if shown.what != what || shown.kind != kind {
        shown = Shown {
            what,
            came: frame,
            since: None,
            kind,
        };
    } else if shown.since.is_none() && frame > shown.came {
        shown.since = Some(now);
    }
    ctx.data_mut(|data| data.insert_temp(mark(layer), shown));
    shown
}

fn mark(layer: Id) -> Id {
    layer.with("ce qu'elle montre")
}

fn shown(ctx: &Context, layer: Id) -> Shown {
    ctx.data(|data| data.get_temp(mark(layer))).unwrap_or_default()
}

/// Où se retient la couche de la question.
fn posed() -> Id {
    Id::unique("Couche de la question")
}

/// Vrai si une question qui peut faire perdre ou exposer quelque chose vient d'arriver : personne n'a encore pu la lire.
fn is_too_soon(ctx: &Context, now: f64) -> bool {
    let layer = ctx.data(|data| data.get_temp::<Id>(posed()));
    let question = layer.map(|layer| shown(ctx, layer));
    question.is_some_and(|question| question.kind == Kind::Discards && question.is_unread(now))
}

/// Ce que l'on voit à un endroit.
#[derive(Clone, Copy, Default, PartialEq)]
struct Seen {
    layer: Option<LayerId>,
    what: Option<Id>,
}

impl Seen {
    fn at(ctx: &Context, at: Pos2) -> Self {
        let layer = ctx.layer_id_at(at);
        let what = layer.and_then(|layer| shown(ctx, layer.id).what);
        Self { layer, what }
    }

    /// Vrai si l'on vise maintenant autre chose, et que l'un des deux se protège. Entre deux couches, voir [`Press::is_uncovered`].
    fn is_replaced_by(self, now: Self) -> bool {
        self != now && (self.what.is_some() || now.what.is_some())
    }
}

/// Le dernier appui.
struct Press {
    at: Pos2,
    time: f64,
    seen: Seen,
    /// Il n'est allé à personne : son relâcher non plus.
    is_lost: bool,
}

impl Press {
    /// Vrai si la couche que l'on visait n'est plus là où l'on a appuyé : un menu s'est fermé, ou un autre est arrivé. Deux couches
    /// côte à côte ne se cachent rien.
    fn is_uncovered(&self, ctx: &Context) -> bool {
        ctx.layer_id_at(self.at) != self.seen.layer
    }
}

/// Dans cette couche, aucun appui ne va à personne à cet endroit, jusqu'à cette heure : ce qui est dessous vient de bouger.
pub fn refuses(ctx: &Context, layer: LayerId, what: Option<(Rect, f64)>) {
    ctx.data_mut(|data| data.insert_temp(refused(layer), what));
}

fn refused(layer: LayerId) -> Id {
    layer.id.with("où les clics se perdent")
}

fn is_refused(ctx: &Context, layer: LayerId, at: Pos2, time: f64) -> bool {
    let what: Option<(Rect, f64)> = ctx.data(|data| data.get_temp(refused(layer))).flatten();
    what.is_some_and(|(place, until)| time < until && place.contains(at))
}

/// Trie les gestes.
#[derive(Default)]
pub struct Echo {
    press: Option<Press>,
}

impl Echo {
    /// Vrai si cet appui va à ce qui est dessous.
    fn presses(&mut self, ctx: &Context, at: Pos2, time: f64) -> bool {
        let now = Seen::at(ctx, at);
        let shown = now.layer.map(|layer| shown(ctx, layer.id)).unwrap_or_default();
        let near = match shown.kind {
            Kind::Message => NEAR,
            Kind::Question | Kind::Discards => WIDE,
        };
        let is_second = |press: &&Press| {
            (time - press.time < DOUBLE || shown.is_unread(time)) && press.at.distance(at) <= near
        };
        let before = self.press.as_ref().filter(is_second);
        let lost = before
            .filter(|press| press.seen.is_replaced_by(now) || press.seen != now && press.is_uncovered(ctx));
        let lost = lost.map(|press| press.seen);
        let lost = lost.or_else(|| {
            let layer = now.layer.filter(|layer| is_refused(ctx, *layer, at, time));
            layer.map(|_| now)
        });
        // Rien n'a été visé : le second clic du même geste, juste après, ne répond pas non plus.
        let lost = lost.or_else(|| is_too_soon(ctx, time).then(Seen::default));
        self.press = Some(Press {
            at,
            time,
            seen: lost.unwrap_or(now),
            is_lost: lost.is_some(),
        });
        lost.is_none()
    }
}

/// Ce que laisse le dernier appui : tant qu'un second clic en serait la suite, ses alentours, et combien de secondes encore. Un
/// second clic y ferait un double clic pour Windows aussi, même si ce qui est dessous a changé.
pub fn around(ctx: &Context) -> Option<(Rect, f64)> {
    let last = ctx.with_plugin(|echo: &mut Echo| echo.press.as_ref().map(|press| (press.at, press.time)));
    let (at, time) = last.flatten()?;
    let left = time + DOUBLE - ctx.input(|input| input.time);
    (left > 0.0).then(|| (Rect::from_center_size(at, Vec2::splat(2.0 * WIDE)), left))
}

impl Plugin for Echo {
    fn debug_name(&self) -> &'static str {
        "Second clic"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let last = ctx.input(|input| input.time);
        let time = input.time.unwrap_or(last + f64::from(input.predicted_dt));
        for event in std::mem::take(&mut input.events) {
            let goes = match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => self.presses(ctx, pos, time),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    let press = self.press.as_ref();
                    // La même couche montre autre chose, avec un bouton du même nom : pour egui, un geste de plus de 6 points n'est
                    // pas un clic.
                    let now = Seen::at(ctx, pos);
                    if press.is_some_and(|press| {
                        press.seen.layer == now.layer && press.seen.is_replaced_by(now) && !press.is_lost
                    }) {
                        input
                            .events
                            .push(Event::PointerMoved(pos + vec2(2.0 * NEAR, 0.0)));
                    }
                    press.is_none_or(|press| !press.is_lost)
                }
                _ => true,
            };
            if goes {
                input.events.push(event);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Area, Modifiers, Order, Sense, pos2};

    const HERE: Pos2 = pos2(50.0, 50.0);

    /// Une fenêtre où une couche montre ce que l'on veut, avec un bouton du même nom.
    struct Stage {
        ctx: Context,
        time: f64,
        /// Ce qu'elle montre.
        kind: Kind,
    }

    impl Stage {
        fn new(kind: Kind) -> Self {
            let ctx = Context::default();
            ctx.add_plugin(Echo::default());
            Self { ctx, time: 0.0, kind }
        }

        /// Une image, à tant de secondes de l'autre. `what` : ce qui se montre. Vrai si le bouton est cliqué.
        fn draws(&mut self, after: f64, what: Option<u32>, events: Vec<Event>) -> bool {
            self.time += after;
            let input = RawInput {
                time: Some(self.time),
                events,
                ..RawInput::default()
            };
            let mut is_clicked = false;
            let mut drawn = self.ctx.run_ui(input, |ui| {
                let layer = Id::unique("Essai");
                let what_id = what.map(Id::unique);
                match self.kind {
                    Kind::Message => shows(ui.ctx(), layer, what_id),
                    kind => asks(ui.ctx(), layer, what_id, kind == Kind::Discards),
                }
                if what.is_some() {
                    let area = Area::new(layer).order(Order::Foreground).fixed_pos(Pos2::ZERO);
                    area.show(ui.ctx(), |ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(100.0, 100.0), Sense::hover());
                        let button = ui.interact(rect, Id::unique("Bouton"), Sense::click());
                        is_clicked = button.clicked();
                    });
                }
            });
            drawn.textures_delta.clear();
            is_clicked
        }

        fn clicks(&mut self, after: f64, what: Option<u32>, at: Pos2) -> bool {
            let down = self.draws(after, what, vec![press(at, true)]);
            self.draws(0.02, what, vec![press(at, false)]) || down
        }
    }

    fn press(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    /// Elle arrive sous un clic : rien n'y répond au même endroit avant une demi-seconde. Pour une question, l'endroit est plus large.
    #[test]
    fn un_second_clic_ne_repond_pas() {
        for (kind, after, aside, answers) in [
            (Kind::Message, 0.1, 0.0, false),
            (Kind::Message, 0.4, 5.0, false),
            (Kind::Message, 0.6, 0.0, true),
            (Kind::Message, 0.1, 15.0, true),
            (Kind::Question, 0.1, 0.0, false),
            (Kind::Question, 0.4, 15.0, false),
            (Kind::Question, 0.6, 0.0, true),
            (Kind::Question, 0.1, 25.0, true),
            (Kind::Discards, 0.1, 25.0, false),
            (Kind::Discards, 0.4, 40.0, false),
            (Kind::Discards, 0.6, 0.0, true),
            (Kind::Discards, 0.6, 40.0, true),
        ] {
            let at = HERE + vec2(aside, 0.0);
            let mut stage = Stage::new(kind);
            stage.draws(1.0, None, vec![]);
            stage.clicks(0.1, None, HERE);
            for _ in 0..2 {
                stage.draws(0.01, Some(1), vec![]);
            }
            assert_eq!(stage.clicks(after, Some(1), at), answers, "{after} {aside}");
            // Un vrai double clic sur la même chose passe toujours.
            assert_eq!(stage.clicks(0.1, Some(1), at), answers, "{after} {aside}");
        }
    }

    /// Elle arrive longtemps après le clic : une question attend d'avoir pu se lire, un message non.
    #[test]
    fn une_question_tardive_se_lit_d_abord() {
        for kind in [Kind::Message, Kind::Question, Kind::Discards] {
            let asks = kind != Kind::Message;
            // Combien de secondes de sa première image à la deuxième, puis au clic.
            for (second, then, answers) in [
                (0.01, 0.1, false),
                (0.8, 0.0, false),
                (0.8, 0.4, false),
                (0.01, 0.6, true),
            ] {
                let mut stage = Stage::new(kind);
                stage.draws(1.0, None, vec![]);
                stage.clicks(0.1, None, HERE);
                stage.draws(1.5, Some(1), vec![]);
                if asks {
                    assert!(stage.ctx.has_requested_repaint(), "{second} {then}");
                }
                if then > 0.0 {
                    stage.draws(second, Some(1), vec![]);
                }
                let after = if then > 0.0 { then } else { second };
                let what = format!("{asks} {second} {then}");
                // Un message, à sa première image, ne fait que se mesurer.
                let answers = answers || !asks && then > 0.0;
                assert_eq!(stage.clicks(after, Some(1), HERE), answers, "{what}");
                // Loin du premier, il répond tout de suite, sauf s'il peut faire perdre ou exposer quelque chose.
                let far = stage.clicks(0.0, Some(1), HERE + vec2(40.0, 0.0));
                assert_eq!(far, answers || kind != Kind::Discards, "{what}");
            }
        }
    }

    /// Un menu qui se ferme, ou qui s'ouvre, sans rien dire de ce qu'il montre : le second clic ne va pas à l'autre couche. À côté, où rien
    /// n'a changé de couche, il y va.
    #[test]
    fn un_second_clic_ne_traverse_pas_ce_qui_se_ferme() {
        let ctx = Context::default();
        ctx.add_plugin(Echo::default());
        let mut time = 0.0;
        let mut draws = |after: f64, has_menu: bool, events: Vec<Event>| {
            time += after;
            let input = RawInput {
                time: Some(time),
                events,
                ..RawInput::default()
            };
            let mut clicked = None;
            let mut drawn = ctx.run_ui(input, |ui| {
                let layers = [("Dessous", true, 200.0), ("Menu", has_menu, 100.0)];
                for (name, _, size) in layers.into_iter().filter(|(_, has, _)| *has) {
                    let order = if size > 100.0 {
                        Order::Middle
                    } else {
                        Order::Foreground
                    };
                    let area = Area::new(Id::unique(name)).order(order).fixed_pos(Pos2::ZERO);
                    area.show(ui.ctx(), |ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                        if ui
                            .interact(rect, Id::unique((name, "bouton")), Sense::click())
                            .clicked()
                        {
                            clicked = Some(name);
                        }
                    });
                }
            });
            drawn.textures_delta.clear();
            clicked
        };
        let edge = pos2(98.0, 50.0);
        for (first, second, at, answers) in [
            (true, false, HERE, None),
            (false, true, HERE, None),
            (true, true, HERE, Some("Menu")),
            (false, false, HERE, Some("Dessous")),
        ] {
            draws(1.0, first, vec![]);
            draws(0.1, first, vec![]);
            draws(0.1, first, vec![press(at, true)]);
            assert!(draws(0.02, first, vec![press(at, false)]).is_some());
            for _ in 0..2 {
                draws(0.01, second, vec![]);
            }
            // Le troisième, tout de suite après, n'y va pas non plus.
            for _ in 0..2 {
                draws(0.1, second, vec![press(at, true)]);
                assert_eq!(
                    draws(0.02, second, vec![press(at, false)]),
                    answers,
                    "{first} {second}"
                );
            }
            draws(0.6, second, vec![press(at, true)]);
            assert!(
                draws(0.02, second, vec![press(at, false)]).is_some(),
                "{first} {second}"
            );
        }
        // Le bord du menu, qui reste.
        draws(1.0, true, vec![]);
        draws(0.1, true, vec![]);
        draws(0.1, true, vec![press(edge, true)]);
        assert_eq!(draws(0.02, true, vec![press(edge, false)]), Some("Menu"));
        let beside = edge + vec2(5.0, 0.0);
        draws(0.1, true, vec![press(beside, true)]);
        assert_eq!(draws(0.02, true, vec![press(beside, false)]), Some("Dessous"));
    }

    /// Perdu parce qu'il venait trop tôt, le premier clic d'un double clic ne laisse pas passer le second, une demi-seconde après
    /// l'arrivée de la question.
    #[test]
    fn un_double_clic_a_cheval_ne_repond_pas() {
        let mut stage = Stage::new(Kind::Discards);
        stage.draws(1.0, None, vec![]);
        for _ in 0..2 {
            stage.draws(0.01, Some(1), vec![]);
        }
        assert!(!stage.clicks(0.4, Some(1), HERE));
        assert!(!stage.clicks(0.15, Some(1), HERE));
        assert!(stage.clicks(0.6, Some(1), HERE));
    }

    /// Une question en remplace une autre, entre deux clics, ou entre l'appui et le relâcher.
    #[test]
    fn une_autre_question_ne_prend_pas_le_clic() {
        let mut stage = Stage::new(Kind::Question);
        stage.draws(1.0, Some(1), vec![]);
        stage.draws(0.1, Some(1), vec![]);
        assert!(stage.clicks(0.6, Some(1), HERE));
        stage.draws(0.02, Some(2), vec![]);
        assert!(!stage.clicks(0.1, Some(2), HERE));
        assert!(stage.clicks(0.6, Some(2), HERE));
        // L'appui sur l'une, le relâcher sur l'autre.
        assert!(!stage.draws(0.6, Some(2), vec![press(HERE, true)]));
        stage.draws(0.7, Some(3), vec![]);
        assert!(!stage.draws(0.1, Some(3), vec![press(HERE, false)]));
        assert!(stage.clicks(0.6, Some(3), HERE));
        // L'appui avant qu'aucune n'arrive.
        stage.draws(0.1, None, vec![]);
        stage.draws(0.6, None, vec![press(HERE, true)]);
        stage.draws(0.7, Some(4), vec![]);
        assert!(!stage.draws(0.1, Some(4), vec![press(HERE, false)]));
    }
}
