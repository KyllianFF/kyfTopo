//! Le second clic d'un double clic ne répond pas à ce qui vient d'arriver sous lui : une question, un message, l'accueil ou son aperçu.
//!
//! Chaque couche dit ce qu'elle montre par [`shows`]. Les gestes se trient ici, avant qu'egui ne les donne à personne.

use eframe::egui::{Context, Event, Id, LayerId, Plugin, PointerButton, Pos2, RawInput, vec2};

/// Le temps et la distance où un second clic est encore le même geste.
const DOUBLE: f64 = 0.5;
const NEAR: f32 = 8.0;

/// Dit ce que montre cette couche. Autre chose qu'à l'image d'avant : un geste commencé avant ne s'y termine pas. Aucun : elle ne se
/// protège pas.
pub fn shows(ctx: &Context, layer: Id, what: Option<Id>) {
    ctx.data_mut(|data| data.insert_temp(mark(layer), what));
}

fn mark(layer: Id) -> Id {
    layer.with("ce qu'elle montre")
}

fn shown(ctx: &Context, layer: Id) -> Option<Id> {
    ctx.data(|data| data.get_temp::<Option<Id>>(mark(layer)))
        .flatten()
}

/// Ce que l'on voit à un endroit.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    layer: Option<LayerId>,
    what: Option<Id>,
}

impl Seen {
    fn at(ctx: &Context, at: Pos2) -> Self {
        let layer = ctx.layer_id_at(at);
        let what = layer.and_then(|layer| shown(ctx, layer.id));
        Self { layer, what }
    }

    /// Vrai si l'on vise maintenant autre chose, et que l'un des deux se protège.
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

/// Trie les gestes.
#[derive(Default)]
pub struct Echo {
    press: Option<Press>,
}

impl Echo {
    /// Vrai si cet appui va à ce qui est dessous.
    fn presses(&mut self, ctx: &Context, at: Pos2, time: f64) -> bool {
        let now = Seen::at(ctx, at);
        let is_second = |press: &&Press| time - press.time < DOUBLE && press.at.distance(at) <= NEAR;
        let before = self.press.as_ref().filter(is_second).map(|press| press.seen);
        let lost = before.filter(|before| before.is_replaced_by(now));
        self.press = Some(Press {
            at,
            time,
            seen: lost.unwrap_or(now),
            is_lost: lost.is_some(),
        });
        lost.is_none()
    }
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
    }

    impl Stage {
        fn new() -> Self {
            let ctx = Context::default();
            ctx.add_plugin(Echo::default());
            Self { ctx, time: 0.0 }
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
                shows(ui.ctx(), layer, what.map(Id::unique));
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

    /// Elle arrive sous un clic : rien n'y répond au même endroit avant une demi-seconde.
    #[test]
    fn un_second_clic_ne_repond_pas() {
        for (after, at, answers) in [
            (0.1, HERE, false),
            (0.4, HERE + vec2(5.0, 0.0), false),
            (0.6, HERE, true),
            (0.1, HERE + vec2(20.0, 0.0), true),
        ] {
            let mut stage = Stage::new();
            stage.draws(1.0, None, vec![]);
            stage.clicks(0.1, None, HERE);
            for _ in 0..2 {
                stage.draws(0.01, Some(1), vec![]);
            }
            assert_eq!(stage.clicks(after, Some(1), at), answers, "{after} {at:?}");
            // Un vrai double clic sur la même chose passe toujours.
            assert_eq!(stage.clicks(0.1, Some(1), at), answers, "{after} {at:?}");
        }
    }

    /// Une question en remplace une autre, entre deux clics, ou entre l'appui et le relâcher.
    #[test]
    fn une_autre_question_ne_prend_pas_le_clic() {
        let mut stage = Stage::new();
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
