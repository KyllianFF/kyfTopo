//! Des suites de réglages au hasard, à graine fixe, mêlés à des suppressions et des copies.

use crate::details::TEXTS;
use crate::{id, list, office, speed, vlan};
use kyf_edit::{Command, Detail, DeviceSetting, History, Ids, LinkSetting, PortSetting, VlanSetting, plan};
use kyf_model::{CableShape, Criticality, DeviceSize, Document, ObjectId, PortMode, Status};

/// Un tirage simple, toujours le même pour une même graine.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    pub(crate) fn one<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())].clone()
    }

    /// Un équipement, parfois absent.
    fn device(&mut self, document: &Document) -> ObjectId {
        let devices = document.devices();
        let device = devices.get(self.roll(devices.len() * 8 + 1) / 8);
        device.map_or(id("absent"), |device| device.id.clone())
    }

    fn port(&mut self) -> ObjectId {
        id(["p1", "p2", "p3", "p4", "p1", "p2", "p3", "p4", "p9"][self.roll(9)])
    }

    fn objects(&mut self, document: &Document) -> Vec<ObjectId> {
        let devices = document.devices().iter().map(|device| device.id.clone());
        let links = document.links().iter().map(|link| link.id.clone());
        let all: Vec<ObjectId> = devices.chain(links).collect();
        let count = if all.is_empty() { 0 } else { self.roll(4) };
        (0..count).map(|_| self.one(&all)).collect()
    }

    fn vlans(&mut self) -> VlanSetting {
        let tagged = self.one(&[None, list("10,20"), list("30-40"), list("4094")]);
        let untagged = self.one(&[None, vlan(1), vlan(10)]);
        match self.roll(6) {
            0 => VlanSetting::Unset,
            1 => VlanSetting::Mode(self.one(&[PortMode::Access, PortMode::Trunk, PortMode::Hybrid])),
            2 => VlanSetting::Access(untagged),
            3 => VlanSetting::Trunk(tagged),
            4 => VlanSetting::Untagged(untagged),
            _ => VlanSetting::Tagged(tagged),
        }
    }

    fn command(&mut self, document: &Document) -> Command {
        let device = self.device(document);
        let objects = self.objects(document);
        let texts = ["", "10.0.0.1/24", " DHCP ", "\u{202e}", "é", &"n".repeat(81)];
        let text = self.one(&texts).to_owned();
        let holder = |dice: &mut Self| (dice.roll(3) > 0).then(|| dice.port());
        match self.roll(22) {
            0 | 1 => Command::SetDevice {
                objects,
                setting: match self.roll(3) {
                    0 => DeviceSetting::Locked(self.roll(2) == 0),
                    1 => DeviceSetting::Size(DeviceSize::Small),
                    _ => DeviceSetting::Size(DeviceSize::Large),
                },
            },
            2..=4 => Command::SetAddress {
                device,
                port: holder(self),
                address: text,
            },
            5 | 6 => Command::MoveAddress {
                device,
                from: holder(self),
                to: holder(self),
            },
            7 => Command::RenamePort {
                device,
                port: self.port(),
                name: text,
            },
            8..=10 => Command::SetPorts {
                device,
                ports: (0..self.roll(4)).map(|_| self.port()).collect(),
                setting: match self.roll(4) {
                    0 => PortSetting::Disabled(self.roll(2) == 0),
                    1 => PortSetting::Speed(self.one(&[None, speed(1_000), speed(10_000_000)])),
                    _ => PortSetting::Vlans(self.vlans()),
                },
            },
            11 | 12 => Command::SetLinkVlans {
                objects,
                setting: self.vlans(),
            },
            13 => Command::SetLink {
                objects,
                setting: match self.roll(2) {
                    0 => LinkSetting::Speed(self.one(&[None, speed(1), speed(25_000)])),
                    _ => LinkSetting::OwnShape(self.one(&[None, Some(CableShape::Angled)])),
                },
            },
            14 => Command::Duplicate { objects },
            15 => Command::AddPort { device },
            16 => Command::RemovePort {
                device,
                port: self.port(),
            },
            17 => Command::DeclareVlan {
                number: self.one(&[1, 10, 30].map(|number| vlan(number).unwrap())),
                name: text,
                color: None,
            },
            18..=20 => Command::SetDetail {
                objects,
                detail: match self.roll(5) {
                    0 => Detail::Status(self.one(&[Status::Active, Status::Planned, Status::Down])),
                    1 => Detail::Criticality(self.one(&[None, Some(Criticality::Critical)])),
                    _ => Detail::Text(
                        self.one(&TEXTS),
                        if self.roll(9) == 0 { text.repeat(51) } else { text },
                    ),
                },
            },
            _ if self.roll(4) == 0 => Command::Delete { objects },
            _ => Command::Rename { device, name: text },
        }
    }
}

#[test]
fn des_reglages_au_hasard_s_annulent_et_se_retablissent() {
    let mut dice = Dice(0xa1);
    let (mut steps, mut refusals, mut idle) = (0, 0, 0);
    for round in 0..40 {
        let start = office();
        let mut draw = Ids::seeded(round);
        let mut history: History = History::default();
        let mut states = vec![start.clone()];
        let mut now = 0;
        for _ in 0..200 {
            let document = states[now].clone();
            match dice.roll(8) {
                0 => {
                    let restored = history.undo(&document).unwrap();
                    now = now.saturating_sub(1);
                    assert!(restored.is_none_or(|restored| restored.document == states[now]));
                }
                1 => {
                    let restored = history.redo(&document).unwrap();
                    now += usize::from(restored.is_some());
                    assert!(restored.is_none_or(|restored| restored.document == states[now]));
                }
                _ => {
                    let command = dice.command(&document);
                    let Ok(transaction) = plan(&document, &command, &mut draw) else {
                        refusals += 1;
                        continue;
                    };
                    let next = document.apply(&transaction.patch).unwrap();
                    assert_eq!(transaction.patch.is_empty(), next == document, "{command:?}");
                    if transaction.patch.is_empty() {
                        idle += 1;
                        continue;
                    }
                    // Aucune adresse vide, qui cacherait celle d'un port.
                    for device in next.devices() {
                        let ports = device.interfaces.iter().map(|port| &port.address);
                        let mut all = ports.chain([&device.address]).flatten();
                        assert!(all.all(|address| !address.is_empty()));
                    }
                    history.push(transaction.patch);
                    states.truncate(now + 1);
                    states.push(next);
                    now += 1;
                    steps += 1;
                }
            }
        }
        let last = states[now].clone();
        let mut document = last.clone();
        while let Some(restored) = history.undo(&document).unwrap() {
            document = restored.document;
        }
        assert_eq!(document, start);
        for _ in 0..now {
            document = history.redo(&document).unwrap().unwrap().document;
        }
        assert_eq!(document, last);
    }
    assert!(
        steps > 1_500 && refusals > 500 && idle > 500,
        "{steps} {refusals} {idle}"
    );
}
