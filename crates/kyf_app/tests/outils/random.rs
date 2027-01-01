//! Des suites d'événements au hasard, à graine fixe : les invariants 11 et 12 du plan, et le critère 10.

use crate::{Bench, Buttons, trio};
use kyf_app::catalog;
use kyf_app::samples::{self, Template};
use kyf_app::shortcuts::{Action, Arrow, Key, Mods};
use kyf_app::tools::{Button, Effect, Input};
use kyf_app::{PlugPort, Side};
use kyf_model::{Device, Document, ObjectId};
use kyf_scene::Point;

/// Un tirage simple, toujours le même pour une même graine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    fn mods(&mut self) -> Mods {
        [
            Mods::NONE,
            Mods::NONE,
            Mods::NONE,
            Mods::SHIFT,
            Mods::CTRL,
            Mods::ALT,
        ][self.roll(6)]
    }

    /// Souvent sur un équipement, parfois n'importe où, bords et dehors compris.
    fn point(&mut self, bench: &Bench) -> Point {
        let devices = bench.session.document().devices();
        if self.roll(3) > 0 && !devices.is_empty() {
            let place = devices[self.roll(devices.len())].position;
            return bench.screen(place.x, place.y);
        }
        Point::new(self.roll(1300) as f64 - 50.0, self.roll(1100) as f64 - 50.0)
    }

    fn key(&mut self) -> (Mods, Key) {
        let arrow = Arrow::ALL[self.roll(4)];
        match self.roll(14) {
            0..=4 => ([Mods::NONE, Mods::SHIFT][self.roll(2)], Key::Arrow(arrow)),
            5 => (Mods::NONE, Key::Delete),
            6 => (Mods::CTRL, Key::Char(['a', 'z', 'y'][self.roll(3)])),
            7 => (Mods::NONE, Key::Char(['v', 'h', '+', '-'][self.roll(4)])),
            8 => (Mods::NONE, Key::Space),
            9 => (Mods::NONE, Key::Enter),
            10 => (Mods::SHIFT, Key::F10),
            11 => (Mods::NONE, Key::Char(['s', 'f', 'c', 'c'][self.roll(4)])),
            12 => (Mods::CTRL, Key::Char(['c', 'v', 'd'][self.roll(3)])),
            _ => (Mods::CTRL, Key::Char(['z', 'y'][self.roll(2)])),
        }
    }
}

/// Des schémas variés. Un équipement sur sept y est verrouillé.
fn documents() -> Vec<Document> {
    let all = [
        trio(),
        samples::siege().unwrap(),
        samples::bundles().unwrap(),
        samples::template(Template::Lab).unwrap(),
        samples::generated(50).unwrap(),
    ];
    let locked = all.into_iter().map(|document| {
        let devices = document.devices().iter().cloned().enumerate();
        let devices = devices.map(|(rank, device)| Device {
            locked: rank % 7 == 3,
            ..device
        });
        Document::new(document.title(), devices.collect(), document.links().to_vec())
            .unwrap()
            .with_aggregates(document.aggregates().to_vec())
            .unwrap()
    });
    locked.collect()
}

/// Un événement au hasard. Les boutons tenus restent d'accord avec ce que la fenêtre a envoyé.
fn step(bench: &mut Bench, dice: &mut Dice) {
    let button = [
        Button::Primary,
        Button::Primary,
        Button::Primary,
        Button::Secondary,
        Button::Middle,
    ][dice.roll(5)];
    let at = dice.point(bench);
    let effect = match dice.roll(13) {
        0 | 1 => {
            bench.mods = dice.mods();
            bench.press_at(at, button)
        }
        2..=5 => bench.give(Input::Move { at }),
        6 | 7 => bench.release_at(at, button),
        8 => {
            let (mods, key) = dice.key();
            bench.key(mods, key)
        }
        9 => {
            let (mods, key) = dice.key();
            bench.repeat(mods, key)
        }
        10 => {
            let (_, key) = dice.key();
            bench.give(Input::KeyUp(key))
        }
        11 => {
            let kinds = catalog::all();
            let kind = &kinds[dice.roll(kinds.len())];
            let from = bench.session.start().map(|device| device.id.clone());
            if let Some(from) = from.filter(|_| dice.roll(2) == 0) {
                bench.tools.attach(kind, None, &from, &mut bench.session);
            } else if dice.roll(2) == 0 {
                bench.tools.arm(kind, &mut bench.session);
            } else {
                bench.tools.carry(kind, &mut bench.session);
                bench.buttons.primary = true;
            }
            Effect::None
        }
        _ => {
            // Un port se change depuis la barre d'un câble, qui se cache tant qu'un autre est en main.
            let links = bench.session.document().links();
            if dice.roll(9) == 0 && !links.is_empty() && bench.tools.cable().is_none() {
                let link = links[dice.roll(links.len())].id.clone();
                let side = [Side::Source, Side::Destination][dice.roll(2)];
                let effect = bench.tools.swap_port(&link, side, &mut bench.session);
                // Dans un agrégat, il ne change pas de port, et le dit.
                assert!(matches!(effect, Effect::None | Effect::Say(_)), "{effect:?}");
            }
            if dice.roll(4) == 0 {
                bench.settle();
            }
            bench.tick(0.016);
            Effect::None
        }
    };
    assert!(!matches!(effect, Effect::Failed(_)), "{effect:?}");
    // Les poignées suivent chaque image, et un menu ouvert reçoit souvent un port, libre ou non.
    bench.session.hover_at(Some(at));
    bench.tools.look(&bench.session);
    let asked = bench.tools.asks();
    let ports = asked.map(|(_, menu)| (menu.ports.clone(), menu.new_kind));
    if let Some((ports, kind)) = ports.filter(|_| dice.roll(2) == 0) {
        let port = match dice.roll(ports.len() + 1) {
            0 => PlugPort::New(kind),
            rank => PlugPort::Existing(ports[rank - 1].id.clone()),
        };
        let effect = bench.tools.plug(port, &mut bench.session);
        assert!(!matches!(effect, Effect::Failed(_)), "{effect:?}");
    }
}

/// L'état que rien ne doit changer : le document, et les pas de chaque côté.
fn state(bench: &Bench) -> (Document, bool, bool) {
    let session = &bench.session;
    (session.document().clone(), session.can_undo(), session.can_redo())
}

/// Invariant 11 : après n'importe quelle suite, abandonner rend le document du début du geste, sans pas.
#[test]
fn abandonner_a_n_importe_quel_moment_ne_change_rien() {
    let mut dice = Dice(0x3b11);
    let mut abandoned = 0;
    for start in documents() {
        for _ in 0..60 {
            let mut bench = Bench::new(start.clone(), [0.4, 1.0, 2.0][dice.roll(3)]);
            for _ in 0..dice.roll(120) {
                step(&mut bench, &mut dice);
            }
            // Rien ne change dans le document tant que dure un geste : son état est celui d'avant.
            let before = state(&bench);
            let is_moving = bench.session.dragged().is_some();
            let was_busy = bench.tools.is_busy();
            let effect = if dice.roll(2) == 0 {
                bench.give(Input::FocusLost)
            } else {
                bench.act(Action::Cancel)
            };
            if is_moving || was_busy {
                assert_eq!(effect, Effect::Taken);
                abandoned += 1;
            }
            assert!(state(&bench) == before);
            assert!(!bench.tools.is_busy() && bench.session.dragged().is_none());
            assert!(bench.tools.frame().is_none() && !bench.tools.scrolls());
            // Ce qui est encore tenu à la main n'a plus aucun effet.
            for arrow in Arrow::ALL {
                bench.repeat(Mods::NONE, Key::Arrow(arrow));
                bench.give(Input::KeyUp(Key::Arrow(arrow)));
            }
            bench.buttons = Buttons::default();
            bench.give(Input::Move {
                at: Point::new(30.0, 40.0),
            });
            bench.tick(0.016);
            assert!(state(&bench) == before);
        }
    }
    assert!(abandoned > 100, "{abandoned}");
}

/// Invariant 11, à chaque étape : le même geste, abandonné après chacun de ses événements.
#[test]
fn chaque_etape_de_chaque_geste_s_abandonne() {
    let at = |x: f64, y: f64| Point::new(x, y);
    // Au-dessus d'un équipement, puis dans le vide ; à la main ; aux flèches.
    for (from, tool) in [
        (at(600.0, 500.0), 'v'),
        (at(500.0, 400.0), 'v'),
        (at(600.0, 500.0), 'h'),
    ] {
        for button in [Button::Primary, Button::Secondary, Button::Middle] {
            for mods in [Mods::NONE, Mods::SHIFT, Mods::CTRL, Mods::ALT] {
                for steps in 0..=5 {
                    for lost in [false, true] {
                        let mut bench = Bench::new(trio(), 1.0);
                        bench.key(Mods::NONE, Key::Char(tool));
                        bench.select("c");
                        bench.mods = mods;
                        let start = bench.session.document().clone();
                        for step in 0..steps {
                            match step {
                                0 => _ = bench.press_at(from, button),
                                1 => bench.move_at(at(from.x + 1.0, from.y)),
                                2 => bench.move_at(at(from.x + 80.0, from.y + 60.0)),
                                3 => bench.move_at(at(5.0, 5.0)),
                                _ => bench.tick(0.05),
                            }
                        }
                        if lost {
                            bench.give(Input::FocusLost);
                        } else {
                            // Ce qui est tenu pour le geste l'est encore.
                            bench.key(mods, Key::Escape);
                        }
                        bench.release_at(at(300.0, 300.0), button);
                        assert_eq!(bench.session.document(), &start);
                        assert!(!bench.session.can_undo());
                    }
                }
            }
        }
    }
}

/// Un équipement verrouillé n'a ni bougé ni disparu. Il prend des câbles : il n'a pu gagner que des ports, à la suite des siens, et des
/// VLAN sur un port qui n'en avait pas.
fn only_gained(before: &Device, last: &Document) -> bool {
    let Some(mut own) = last.device(&before.id).cloned() else {
        return false;
    };
    if own.interfaces.len() < before.interfaces.len() {
        return false;
    }
    own.interfaces.truncate(before.interfaces.len());
    for (port, old) in own.interfaces.iter_mut().zip(&before.interfaces) {
        if old.vlans.is_none() {
            port.vlans = None;
        }
    }
    own == *before
}

/// Critère 10, et l'historique : quoi qu'il se passe, tout annuler rend le document de départ, et tout rétablir le dernier. Aucun
/// câble ni agrégat ne désigne un absent.
#[test]
fn tout_s_annule_et_se_retablit() {
    let mut dice = Dice(0x3b14);
    let (mut steps, mut deleted, mut added, mut linked) = (0, 0, 0, 0);
    for start in documents() {
        let locked: Vec<Device> = start
            .devices()
            .iter()
            .filter(|device| device.locked)
            .cloned()
            .collect();
        for _ in 0..12 {
            let mut bench = Bench::new(start.clone(), 0.7);
            for _ in 0..1_000 {
                step(&mut bench, &mut dice);
            }
            bench.act(Action::Cancel);
            let last = bench.session.document().clone();
            assert!(last.dangling().len() <= start.dangling().len());
            assert!(locked.iter().all(|device| only_gained(device, &last)));
            deleted += missing(&start, &last);
            added += missing(&last, &start);
            let known = |id: &ObjectId| start.links().iter().any(|link| link.id == *id);
            linked += last.links().iter().filter(|link| !known(&link.id)).count();
            let chosen = bench.session.selection();
            let links: Vec<_> = last.links().iter().map(|link| &link.id).collect();
            assert!(
                chosen
                    .iter()
                    .all(|id| last.device(id).is_some() || links.contains(&id))
            );
            let mut undone = 0;
            while bench.session.undo().unwrap() {
                undone += 1;
            }
            assert_eq!(bench.session.document(), &start);
            assert!(!bench.session.is_changed());
            // Pas plus : la suite a pu elle-même finir sur des pas annulés.
            assert!((0..undone).all(|_| bench.session.redo().unwrap()));
            steps += undone;
            assert_eq!(bench.session.document(), &last);
            // Invariant 12 : le plan montré est celui du document, jamais un plus ancien.
            bench.settle();
            assert_eq!(&**bench.session.plan().document(), &last);
        }
    }
    let counts = format!("{steps} pas, {deleted} supprimés, {added} ajoutés, {linked} câbles");
    assert!(
        steps > 400 && deleted > 50 && added > 50 && linked > 50,
        "{counts}"
    );
}

/// Les équipements du premier que le second n'a pas.
fn missing(of: &Document, other: &Document) -> usize {
    let devices = of.devices().iter();
    devices.filter(|device| other.rank(&device.id).is_none()).count()
}

/// Invariant 12 : un plan calculé avant un autre changement est jeté, même au milieu d'un geste.
#[test]
fn un_plan_perime_n_est_jamais_montre() {
    let mut bench = Bench::new(trio(), 1.0);
    bench.drag((0.0, 0.0), (0.0, 200.0));
    let late = bench.session.draft().unwrap();
    bench.press(0.0, 200.0);
    bench.move_to(-100.0, 200.0);
    // Le plan du premier geste arrive pendant le second : il est à jour, et le geste continue.
    let shown = bench.session.draft().unwrap().compute();
    assert!(bench.session.receive(shown));
    bench.move_to(-200.0, 200.0);
    bench.release(-200.0, 200.0);
    let version = bench.session.version();
    assert!(!bench.session.receive(late.compute()));
    assert!(
        bench
            .session
            .draft()
            .is_some_and(|draft| draft.version() == version)
    );
    bench.settle();
    assert_eq!(bench.places()[0], (-200.0, 200.0));
    assert_eq!(bench.session.plan().version(), version);
}
