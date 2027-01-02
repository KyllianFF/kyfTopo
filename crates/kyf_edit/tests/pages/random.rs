//! Des suites de commandes au hasard sur plusieurs pages, à graine fixe.

use crate::drawn::furnished;
use crate::{at, id, one, three};
use kyf_edit::{
    Arrange, Clip, Command, History, Ids, PageCommand, Plug, PlugPort, RelationSetting, plan, plan_on,
};
use kyf_model::{Document, ObjectId, Page, PortKind, Position, RelationKind, Status};
use std::collections::HashMap;
use std::sync::Arc;

/// Un tirage simple, toujours le même pour une même graine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    fn place(&mut self) -> Position {
        let mut one = || self.roll(1_601) as f64 - 800.0;
        at(one(), one())
    }

    /// Des équipements de cette page, des câbles et des relations du schéma, dans le désordre.
    fn objects(&mut self, document: &Document, sheet: &Document) -> Vec<ObjectId> {
        let devices = sheet.devices().iter().map(|device| &device.id);
        let links = document.links().iter().map(|link| &link.id);
        let relations = document.relations().iter().map(|own| &own.id);
        let all: Vec<&ObjectId> = devices.chain(links).chain(relations).collect();
        let count = if all.is_empty() { 0 } else { self.roll(5) };
        (0..count).map(|_| all[self.roll(all.len())].clone()).collect()
    }

    fn plug(&mut self, sheet: &Document) -> Plug {
        let devices = sheet.devices();
        let device = devices.get(self.roll(devices.len()));
        Plug {
            device: device.map_or(id("absent"), |device| device.id.clone()),
            port: [PlugPort::Unnamed, PlugPort::New(PortKind::Copper)][self.roll(2)].clone(),
        }
    }

    /// Une relation à noter, parfois vers soi-même.
    fn relate(&mut self, sheet: &Document) -> Command {
        let [a, b] = [(); 2].map(|()| self.plug(sheet).device);
        Command::Relate {
            a,
            b,
            kind: [RelationKind::Vpn, RelationKind::Storage][self.roll(2)],
            name: ["", "SQL"][self.roll(2)].to_owned(),
        }
    }

    fn relation(&mut self, document: &Document) -> Command {
        let own = document.relations().get(self.roll(document.relations().len()));
        Command::SetRelation {
            relation: own.map_or(id("absente"), |own| own.id.clone()),
            setting: match self.roll(4) {
                0 => RelationSetting::Turned,
                1 => RelationSetting::Kind(RelationKind::Wifi),
                2 => RelationSetting::Status([Status::Planned, Status::Active][self.roll(2)]),
                _ => RelationSetting::Name(["", "Sauvegarde"][self.roll(2)].to_owned()),
            },
        }
    }

    fn command(&mut self, document: &Document, sheet: &Document, here: usize) -> Command {
        let objects = self.objects(document, sheet);
        let count = document.page_count();
        // Parfois une page de trop.
        let page = self.roll(count * 8 + 1) / 8;
        match self.roll(25) {
            0..=2 => Command::Move {
                objects,
                by: self.place(),
            },
            3 => Command::Arrange {
                objects,
                how: [Arrange::Row, Arrange::Column, Arrange::Spread][self.roll(3)],
            },
            4 | 5 => Command::Delete { objects },
            6 | 7 => Command::Add {
                kind: "switch".to_owned(),
                at: self.place(),
            },
            8 => Command::Duplicate { objects },
            9 => {
                let own = sheet.devices().iter().take(3).map(|own| own.id.clone());
                match Clip::copy(sheet, &own.collect::<Vec<_>>()) {
                    Ok(Some(clip)) => Command::Paste {
                        clip: Arc::new(clip),
                        by: self.place(),
                    },
                    _ => Command::Delete { objects },
                }
            }
            10 | 11 => Command::Connect {
                a: self.plug(sheet),
                b: self.plug(sheet),
                medium: None,
            },
            12 => Command::Pages(PageCommand::Add { after: page }),
            13 => Command::Pages(PageCommand::Rename {
                page,
                name: ["", "Étage 1", "Baie"][self.roll(3)].to_owned(),
            }),
            14 => Command::Pages(PageCommand::Move {
                page,
                to: self.roll(count),
            }),
            15 if count < 8 => Command::Pages(PageCommand::Duplicate { page }),
            16 | 17 => Command::Pages(PageCommand::Remove { page }),
            18 | 19 => Command::Pages(PageCommand::Show {
                objects,
                from: here,
                on: (self.roll(5) > 0).then_some(page),
            }),
            20..=22 => self.relate(sheet),
            23 => self.relation(document),
            _ => Command::Pages(PageCommand::Erase { objects }),
        }
    }
}

/// Ce que montre chaque page, par son identifiant. Une page seule, elle, dit encore son nom : il n'est pas de ce qu'elle montre.
fn sheets(document: &Document) -> HashMap<ObjectId, Document> {
    let whole = Arc::new(document.clone());
    let pages = document.pages().iter().enumerate();
    let sheets = pages.map(|(rank, page)| {
        let sheet = whole.on_page(rank);
        let (devices, links) = (sheet.devices().to_vec(), sheet.links().to_vec());
        let bare = Document::new(sheet.title(), devices, links)
            .and_then(|bare| bare.with_areas(sheet.areas().to_vec()))
            .and_then(|bare| bare.with_notes(sheet.notes().to_vec()))
            .and_then(|bare| bare.with_relations(sheet.relations().to_vec()));
        (page.id.clone(), bare.unwrap())
    });
    sheets.collect()
}

fn places(sheet: &Document) -> Vec<(ObjectId, Position)> {
    let devices = sheet.devices().iter();
    devices
        .map(|device| (device.id.clone(), device.position))
        .collect()
}

/// Ce que la commande n'avait pas à changer.
fn check(before: &Document, after: &Document, page: usize, command: &Command) {
    let here = before.pages().get(page).map(|page| &page.id);
    let new = sheets(after);
    for (id, before) in &sheets(before) {
        let Some(after) = new.get(id) else {
            assert!(matches!(command, Command::Pages(PageCommand::Remove { .. })));
            continue;
        };
        match command {
            Command::Pages(
                PageCommand::Add { .. }
                | PageCommand::Rename { .. }
                | PageCommand::Move { .. }
                | PageCommand::Duplicate { .. },
            ) => assert_eq!(before, after, "{command:?}"),
            Command::Move { .. } | Command::Arrange { .. } if Some(id) != here => {
                assert_eq!(before, after, "{command:?}");
            }
            // Ailleurs, rien ne bouge, et rien ne part que du schéma entier.
            Command::Delete { .. }
            | Command::Add { .. }
            | Command::Duplicate { .. }
            | Command::Paste { .. }
            | Command::Connect { .. }
                if Some(id) != here =>
            {
                assert_eq!(places(before), places(after), "{command:?}");
            }
            Command::Pages(PageCommand::Show { .. }) => {
                let (before, after) = (places(before), places(after));
                assert!(before.iter().all(|place| after.contains(place)), "{command:?}");
            }
            _ => {}
        }
    }
}

/// Dès deux pages, chaque objet dit la sienne ; quand il n'en reste qu'une, plus aucun.
fn check_pages(document: &Document) {
    let is_paged = document.page_count() > 1;
    let devices = document.devices().iter();
    for (page, others) in devices.map(|own| (&own.page, own.elsewhere.len())) {
        assert!(page.is_some() == is_paged && (is_paged || others == 0));
    }
    let links = document.links().iter();
    let links = links.map(|own| (&own.page, own.elsewhere.len()));
    let areas = document.areas().iter().map(|own| (&own.page, 0));
    let notes = document.notes().iter().map(|own| (&own.page, 0));
    let relations = document.relations().iter();
    let relations = relations.map(|own| (&own.page, own.elsewhere.len()));
    for (page, others) in links.chain(areas).chain(notes).chain(relations) {
        assert!(page.is_some() == is_paged && (is_paged || others == 0));
    }
}

#[test]
fn des_commandes_au_hasard_sur_plusieurs_pages_s_annulent() {
    let mut dice = Dice(0x2f01);
    let (mut steps, mut refusals, mut most, mut alone) = (0, 0, 0, 0);
    for round in 0..40 {
        // « three » ne dit pas toutes ses pages : un fichier ouvert, lui, les dit.
        let start = match round % 5 {
            0 => one(),
            1 => three(),
            2 => furnished(one(), false),
            3 => furnished(three(), true),
            _ => furnished(three(), true).explicit().into_owned(),
        };
        let says = !matches!(round % 5, 1 | 3);
        let mut draw = Ids::seeded(round);
        let mut history: History = History::default();
        let mut states = vec![start.clone()];
        let mut now = 0;
        for _ in 0..150 {
            let document = states[now].clone();
            most = most.max(document.page_count());
            alone += usize::from(document.page_count() == 1);
            match dice.roll(6) {
                0 => {
                    if let Some(restored) = history.undo(&document).unwrap() {
                        now -= 1;
                        assert_eq!(restored.document, states[now]);
                    }
                }
                1 => {
                    if let Some(restored) = history.redo(&document).unwrap() {
                        now += 1;
                        assert_eq!(restored.document, states[now]);
                    }
                }
                _ => {
                    let page = dice.roll(document.page_count());
                    let sheet = Arc::new(document.clone()).on_page(page);
                    let command = dice.command(&document, &sheet, page);
                    let Ok(done) = plan_on(&document, &sheet, page, &command, &mut draw) else {
                        refusals += 1;
                        continue;
                    };
                    let next = document.apply(&done.patch).unwrap();
                    assert_eq!(next.apply(&done.patch.reversed()).unwrap(), document);
                    check(&document, &next, page, &command);
                    if says {
                        check_pages(&next);
                    }
                    if done.patch.is_empty() {
                        continue;
                    }
                    history.push(done.patch);
                    states.truncate(now + 1);
                    states.push(next);
                    now += 1;
                    steps += 1;
                }
            }
        }
        let mut document = states[now].clone();
        while let Some(restored) = history.undo(&document).unwrap() {
            document = restored.document;
        }
        assert_eq!(document, start);
    }
    let counts = format!("{steps} {refusals} {most} {alone}");
    assert!(
        steps > 2_000 && refusals > 50 && most > 5 && alone > 200,
        "{counts}"
    );
}

/// Avec une seule page, écrite ou non, une commande fait exactement ce qu'elle faisait avant les pages.
#[test]
fn avec_une_seule_page_rien_ne_change() {
    let mut dice = Dice(0x77);
    let bare = one();
    let page = Page {
        id: id("p"),
        name: "Siège".to_owned(),
    };
    let (devices, links) = (bare.devices().to_vec(), bare.links().to_vec());
    let named = Document::paged(bare.title(), vec![page], devices, links).unwrap();
    for start in [bare, named] {
        let mut document = start.clone();
        for _ in 0..300 {
            let command = dice.command(&document, &document, 0);
            if matches!(command, Command::Pages(_)) {
                continue;
            }
            let (mut one, mut other) = (Ids::seeded(3), Ids::seeded(3));
            let wanted = plan(&document, &command, &mut one);
            let done = plan_on(&document, &document, 0, &command, &mut other);
            assert_eq!(done, wanted);
            if let Ok(done) = done {
                assert!(done.report.paged.is_none());
                document = document.apply(&done.patch).unwrap();
            }
            if document.devices().is_empty() || document.devices().len() > 60 {
                document = start.clone();
            }
        }
    }
}
