//! Des documents tirés au hasard, à graine fixe : toutes les valeurs que le modèle accepte, textes difficiles compris.

use kyf_format::{Route, RouteShape, Routes};
use kyf_model::*;
use std::sync::Arc;

/// SplitMix64.
pub struct Dice(pub u64);

const TEXTS: [&str; 12] = [
    "",
    "SW-1",
    "Cœur « A »",
    "guillemet \" et barre \\",
    "\u{1}\u{1f}\n\t",
    "👩\u{200d}💻 émoji",
    "日本語",
    "\u{7f}\u{85}\u{2028}",
    "</script>",
    "\\u0041",
    "é\u{301}",
    "10.0.0.1/24",
];

impl Dice {
    pub fn next(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % most as u64) as usize
    }

    fn is(&mut self) -> bool {
        self.next(2) == 0
    }

    fn one<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.next(all.len())]
    }

    fn maybe<T>(&mut self, value: impl FnOnce(&mut Self) -> T) -> Option<T> {
        self.is().then(|| value(self))
    }

    /// Un nombre du plan : rond, à virgule, minuscule, ou au bord.
    fn number(&mut self, most: f64) -> f64 {
        let share = self.next(1 << 53) as f64 / (1u64 << 53) as f64;
        match self.next(8) {
            0 => 0.0,
            1 => -0.0,
            2 => most,
            3 => -most,
            4 => (share * 200.0).round() - 100.0,
            5 => -share * 1e-300,
            6 => -share * 0.001,
            _ => (2.0 * share - 1.0) * most,
        }
    }

    fn text(&mut self) -> String {
        self.one(&TEXTS).to_owned()
    }

    fn position(&mut self) -> Position {
        Position {
            x: self.number(MAX_COORDINATE),
            y: self.number(MAX_COORDINATE),
        }
    }

    fn vlan_id(&mut self) -> VlanId {
        VlanId::new(1 + self.next(4094) as u16).unwrap()
    }

    fn vlans(&mut self) -> PortVlans {
        let ranges: Vec<String> = (0..self.next(5))
            .map(|_| {
                let first = 1 + self.next(4094);
                format!("{first}-{}", first + self.next(4095 - first))
            })
            .collect();
        PortVlans {
            mode: self.one(&[PortMode::Access, PortMode::Trunk, PortMode::Hybrid]),
            untagged: self.maybe(Self::vlan_id),
            tagged: VlanList::parse(&ranges.join(",")),
            voice: None,
        }
    }

    /// Des détails, une fois sur quatre : la plupart des objets n'en ont pas.
    fn rarely<T: Default + PartialEq>(&mut self, value: impl FnOnce(&mut Self) -> T) -> Option<Arc<T>> {
        (self.next(4) == 0).then(|| value(self)).and_then(noted)
    }

    fn texts(&mut self, most: usize) -> Vec<String> {
        (0..self.next(most)).map(|_| self.text()).collect()
    }

    fn details(&mut self) -> DeviceDetails {
        let mut own = DeviceDetails {
            status: self.one(&STATES),
            criticality: self.maybe(|dice| {
                dice.one(&[Criticality::Normal, Criticality::Important, Criticality::Critical])
            }),
            tags: self.texts(3),
            ..DeviceDetails::default()
        };
        for (_, _, text) in own.texts_mut() {
            *text = self.text();
        }
        own.members = (0..self.next(3))
            .map(|_| Member {
                name: self.text(),
                model: self.text(),
                serial: self.text(),
            })
            .collect();
        own.properties = (0..self.next(3))
            .map(|_| Property {
                name: format!("n{}", self.text()),
                value: self.text(),
            })
            .collect();
        own
    }

    fn port_details(&mut self) -> PortDetails {
        PortDetails {
            description: self.text(),
            poe: self.text(),
            macs: self.texts(3),
            more_addresses: self.texts(3),
            parent: self.maybe(|dice| port_id(dice.next(5))),
        }
    }

    fn link_details(&mut self) -> LinkDetails {
        let mut own = LinkDetails {
            status: self.one(&STATES),
            length: self.maybe(|dice| dice.number(MAX_LENGTH).abs()),
            ..LinkDetails::default()
        };
        for (_, _, text) in own.texts_mut() {
            *text = self.text();
        }
        own
    }

    /// Des détails, à une partie de ce qui peut en avoir. Ceux qui ne disent rien restent absents.
    fn detail(
        &mut self,
        devices: &mut [Device],
        links: &mut [Link],
        (groups, vlans): (&mut [Aggregate], &mut [Vlan]),
    ) {
        for device in devices {
            device.details = self.rarely(Self::details);
            for port in &mut device.interfaces {
                port.details = self.rarely(Self::port_details);
                if let Some(vlans) = &mut port.vlans {
                    vlans.voice = self.maybe(Self::vlan_id);
                }
            }
        }
        for link in links {
            link.details = self.rarely(Self::link_details);
        }
        for group in groups {
            group.lacp = self.maybe(|dice| dice.one(&[Lacp::Active, Lacp::Passive, Lacp::Static]));
        }
        for vlan in vlans {
            vlan.details = self
                .maybe(|dice| VlanDetails {
                    usage: dice.one(&["", "servers", "dmz", "Caisses « 2 »"]).to_owned(),
                    description: dice.text(),
                    subnets: dice.texts(3),
                })
                .and_then(noted);
        }
    }

    fn ignored(&mut self) -> Vec<Ignored> {
        let cited = |dice: &mut Self| Cited {
            object: ObjectId::new(format!("d{}", dice.next(9))),
            port: dice.maybe(|dice| port_id(dice.next(5))),
        };
        (0..self.next(4))
            .map(|_| Ignored {
                rule: format!("r{}", self.text()),
                objects: (0..self.next(4)).map(|_| cited(self)).collect(),
            })
            .collect()
    }

    fn speed(&mut self) -> Speed {
        Speed::from_mbits(1 + self.next(Speed::MAX as usize) as u32).unwrap()
    }

    fn interface(&mut self, id: ObjectId) -> Interface {
        let kinds = [
            PortKind::Copper,
            PortKind::Fiber,
            PortKind::Radio,
            PortKind::Virtual,
            PortKind::Console,
            PortKind::Storage,
            PortKind::Usb,
            PortKind::Other,
        ];
        let natures = [
            PortNature::Physical,
            PortNature::SubInterface,
            PortNature::Vlan,
            PortNature::Virtual,
            PortNature::Loopback,
        ];
        let roles = [
            PortRole::Access,
            PortRole::Uplink,
            PortRole::Management,
            PortRole::Wan,
            PortRole::Lan,
            PortRole::Storage,
            PortRole::Console,
        ];
        Interface {
            kind: self.one(&kinds),
            shared: self.is(),
            nature: self.one(&natures),
            role: self.maybe(|dice| dice.one(&roles)),
            disabled: self.is(),
            wired_elsewhere: self.is(),
            speed: self.maybe(Self::speed),
            vlans: self.maybe(Self::vlans),
            address: self.maybe(Self::text),
            ..Interface::new(id, self.text())
        }
    }

    fn device(&mut self, rank: usize) -> Device {
        let name = self.text();
        let kind = self.one(&["switch", "routeur", "", "type inconnu « 7 »"]);
        let ports = (0..self.next(4))
            .map(|port| self.interface(port_id(port)))
            .collect();
        Device {
            size: self.one(&[DeviceSize::Small, DeviceSize::Normal, DeviceSize::Large]),
            address: self.maybe(Self::text),
            interfaces: ports,
            locked: self.is(),
            ..Device::new(ObjectId::new(format!("d{rank}")), kind, name, self.position())
        }
    }

    fn end(&mut self, devices: usize) -> End {
        End {
            device: ObjectId::new(format!("d{}", self.next(devices))),
            // Elle peut manquer à l'équipement.
            interface: self.maybe(|dice| port_id(dice.next(5))),
        }
    }

    fn link(&mut self, rank: usize, devices: usize) -> Link {
        let media = [
            Medium::Copper,
            Medium::SingleModeFiber,
            Medium::MultiModeFiber,
            Medium::Dac,
            Medium::Aoc,
            Medium::Radio,
            Medium::Cellular,
            Medium::FibreChannel,
            Medium::Usb,
            Medium::Console,
            Medium::Virtual,
            Medium::Wan,
            Medium::HighAvailability,
            Medium::Custom,
        ];
        let (a, b) = (self.end(devices), self.end(devices));
        Link {
            style: self.maybe(|dice| dice.one(&[LineStyle::Dashed, LineStyle::Dotted])),
            shape: self
                .maybe(|dice| dice.one(&[CableShape::Straight, CableShape::Angled, CableShape::Curved])),
            waypoints: if self.is() {
                (0..self.next(4)).map(|_| self.position()).collect()
            } else {
                Vec::new()
            },
            landing: self.maybe(|dice| {
                let place = dice.number(MAX_LANDING);
                if dice.is() {
                    Landing::Horizontal(place)
                } else {
                    Landing::Vertical(place)
                }
            }),
            bend: self.maybe(|dice| dice.number(MAX_BEND)),
            speed: self.maybe(Self::speed),
            shows_ports: self.maybe(Self::is),
            ..Link::new(ObjectId::new(format!("l{rank}")), a, b, self.one(&media))
        }
    }

    fn route(&mut self) -> Route {
        let shapes = [
            RouteShape::VerticalZ,
            RouteShape::HorizontalZ,
            RouteShape::VerticalL,
            RouteShape::HorizontalL,
        ];
        Route {
            shape: self.one(&shapes),
            start: self.number(MAX_COORDINATE),
            end: self.number(MAX_COORDINATE),
            middle: self.number(MAX_COORDINATE),
            landing: self.maybe(|dice| dice.number(MAX_LANDING)),
        }
    }
}

fn port_id(rank: usize) -> ObjectId {
    ObjectId::new(["i1", "i \"2\"", "é", "i\\4", "absente"][rank])
}

impl Dice {
    /// Une page pour un objet, et d'autres, toutes différentes.
    fn sheets(&mut self, pages: &[Page]) -> (Option<ObjectId>, Vec<ObjectId>) {
        let Some(first) = pages.first() else {
            return (None, Vec::new());
        };
        let home = self.maybe(|dice| pages[dice.next(pages.len())].id.clone());
        let own = home.clone().unwrap_or_else(|| first.id.clone());
        let mut others: Vec<ObjectId> = Vec::new();
        for _ in 0..self.next(4) {
            let page = &pages[self.next(pages.len())].id;
            if *page != own && !others.contains(page) {
                others.push(page.clone());
            }
        }
        (home, others)
    }

    fn spread_device(&mut self, device: &mut Device, pages: &[Page]) {
        let (home, others) = self.sheets(pages);
        device.page = home;
        let places = others.into_iter().map(|page| Presence {
            page,
            position: self.position(),
        });
        device.elsewhere = places.collect();
    }

    fn spread_link(&mut self, link: &mut Link, pages: &[Page]) {
        let (home, others) = self.sheets(pages);
        link.page = home;
        let traces = others.into_iter().map(|page| {
            let other = self.link(0, 1);
            Trace {
                page,
                waypoints: other.waypoints,
                landing: other.landing,
                bend: other.bend,
            }
        });
        link.elsewhere = traces.filter(|trace| !trace.is_empty()).collect();
    }

    /// Des routes pour une partie des câbles, sur les pages où ils se dessinent.
    fn routes(&mut self, document: &Document) -> Routes {
        let mut routes = Routes::new();
        for link in document.links() {
            let home = document.page_rank(link.page.as_ref()).unwrap();
            for page in 0..document.page_count() {
                let id = document.pages().get(page).map(|page| &page.id);
                let trace = link.elsewhere.iter().find(|trace| Some(&trace.page) == id);
                let (waypoints, landing) = match trace {
                    _ if page == home => (&link.waypoints[..], link.landing),
                    Some(trace) => (&trace.waypoints[..], trace.landing),
                    None if document.shows(link, page) => (&[][..], None),
                    None => continue,
                };
                if waypoints.is_empty() && landing.is_none() && self.is() {
                    routes.set(page, link.id.clone(), self.route());
                }
            }
        }
        routes
    }
}

impl Dice {
    fn group(&mut self) -> Option<ObjectId> {
        self.maybe(|dice| ObjectId::new(["g1", "groupe \"2\""][dice.next(2)]))
    }

    fn extent(&mut self) -> Extent {
        let mut side = || match self.next(4) {
            0 => MIN_SIDE,
            1 => MAX_SIDE,
            _ => self.number(MAX_SIDE).abs().max(MIN_SIDE),
        };
        Extent {
            width: side(),
            height: side(),
        }
    }

    fn color(&mut self) -> Option<Color> {
        self.maybe(|dice| Color([dice.next(256) as u8, dice.next(256) as u8, 7]))
    }

    fn area(&mut self, rank: usize, pages: &[Page]) -> Area {
        Area {
            page: self.sheets(pages).0,
            kind: self.one(&AREAS),
            shape: self.one(&[AreaShape::Rectangle, AreaShape::Rounded]),
            name: self.text(),
            color: self.color(),
            locked: self.is(),
            group: self.group(),
            ..Area::new(ObjectId::new(format!("z{rank}")), self.position(), self.extent())
        }
    }

    fn note(&mut self, rank: usize, pages: &[Page]) -> Note {
        let kind = self.one(&NOTES);
        Note {
            page: self.sheets(pages).0,
            size: self.maybe(Self::extent),
            tip: self.maybe(Self::position),
            angle: self.number(MAX_ANGLE),
            color: self.color(),
            image: self.maybe(|dice| ImageName {
                hash: [dice.next(256) as u8; 32],
                kind: dice.one(&[ImageKind::Png, ImageKind::Jpeg]),
            }),
            group: self.group(),
            ..Note::new(
                ObjectId::new(format!("n{rank}")),
                kind,
                self.text(),
                self.position(),
            )
        }
    }

    fn relation(&mut self, rank: usize, devices: usize, pages: &[Page]) -> Relation {
        let (home, others) = self.sheets(pages);
        let [a, b] = [0; 2].map(|_| ObjectId::new(format!("d{}", self.next(devices))));
        let others = others.into_iter().map(|page| Course {
            page,
            waypoints: (0..1 + self.next(3)).map(|_| self.position()).collect(),
        });
        let elsewhere = others.collect();
        Relation {
            name: self.text(),
            page: home,
            waypoints: (0..self.next(4)).map(|_| self.position()).collect(),
            elsewhere,
            status: self.one(&[Status::Active, Status::Planned, Status::Maintenance, Status::Down]),
            ..Relation::new(ObjectId::new(format!("r{rank}")), self.one(&RELATIONS), a, b)
        }
    }

    /// Des zones, des notes et des relations, trois fois sur quatre.
    fn drawn(&mut self, document: Document) -> Document {
        let pages = document.pages().to_vec();
        let (devices, most) = (document.devices().len(), if self.next(4) == 0 { 1 } else { 5 });
        let areas = (0..self.next(most)).map(|rank| self.area(rank, &pages)).collect();
        let notes = (0..self.next(most)).map(|rank| self.note(rank, &pages)).collect();
        let count = self.next(most);
        let relations = (0..count).map(|rank| self.relation(rank, devices, &pages));
        let relations = relations.collect();
        let document = document.with_areas(areas).unwrap().with_notes(notes).unwrap();
        document.with_relations(relations).unwrap()
    }
}

pub const AREAS: [AreaKind; 5] = [
    AreaKind::Zone,
    AreaKind::Site,
    AreaKind::Building,
    AreaKind::Room,
    AreaKind::Group,
];
pub const NOTES: [NoteKind; 11] = [
    NoteKind::Text,
    NoteKind::Note,
    NoteKind::Info,
    NoteKind::Warning,
    NoteKind::Routing,
    NoteKind::Rectangle,
    NoteKind::Ellipse,
    NoteKind::Cloud,
    NoteKind::Cylinder,
    NoteKind::Arrow,
    NoteKind::Image,
];
pub const RELATIONS: [RelationKind; 15] = [
    RelationKind::Dependency,
    RelationKind::Hosting,
    RelationKind::Cluster,
    RelationKind::HighAvailability,
    RelationKind::Wifi,
    RelationKind::Vpn,
    RelationKind::Carrier,
    RelationKind::Storage,
    RelationKind::Volume,
    RelationKind::ContainerNetwork,
    RelationKind::DataFlow,
    RelationKind::Management,
    RelationKind::Authentication,
    RelationKind::Backup,
    RelationKind::Monitoring,
];

const STATES: [Status; 4] = [Status::Active, Status::Planned, Status::Maintenance, Status::Down];
const VIEWS: [View; 5] = [
    View::Physical,
    View::Logical,
    View::Virtualization,
    View::Storage,
    View::Simple,
];

/// Un document, et des routes pour une partie de ses câbles. Une fois sur deux, il a des pages.
pub fn document(seed: u64) -> (Document, Routes) {
    let mut dice = Dice(seed);
    let count = 1 + dice.next(8);
    let mut devices: Vec<Device> = (0..count).map(|rank| dice.device(rank)).collect();
    let mut links: Vec<Link> = (0..dice.next(10)).map(|rank| dice.link(rank, count)).collect();
    let pages = if dice.is() { dice.next(6) } else { 0 };
    let pages = (0..pages).map(|rank| Page {
        id: ObjectId::new(format!("page \"{rank}\"")),
        name: dice.text(),
    });
    let pages: Vec<Page> = pages.collect();
    for device in &mut devices {
        dice.spread_device(device, &pages);
    }
    for link in &mut links {
        dice.spread_link(link, &pages);
    }
    for device in &mut devices {
        device.group = dice.group();
    }
    let aggregates = (0..dice.next(4)).map(|rank| Aggregate {
        vlans: dice.maybe(Dice::vlans),
        ..Aggregate::new(
            ObjectId::new(format!("a{rank}")),
            ObjectId::new(format!("d{}", dice.next(count))),
            dice.text(),
            (0..1 + dice.next(3)).map(port_id).collect(),
        )
    });
    let mut aggregates: Vec<Aggregate> = aggregates.collect();
    let vlans = (0..dice.next(4)).map(|rank| Vlan {
        id: ObjectId::new(format!("v{rank}")),
        number: dice.vlan_id(),
        name: dice.text(),
        color: dice.maybe(|dice| Color([dice.next(256) as u8, dice.next(256) as u8, 7])),
        details: None,
    });
    let mut vlans: Vec<Vlan> = vlans.collect();
    // Un autre tirage : sans détail, chaque graine donne le même schéma qu'avant.
    let mut other = Dice(!seed);
    other.detail(&mut devices, &mut links, (&mut aggregates, &mut vlans));
    let document = Document::paged(dice.text(), pages, devices, links)
        .unwrap()
        .with_aggregates(aggregates)
        .unwrap()
        .with_vlans(vlans)
        .unwrap()
        .with_description(other.text())
        .unwrap()
        .with_ignored(other.ignored())
        .unwrap()
        .with_view(other.one(&VIEWS))
        .with_cabling(Cabling {
            shape: dice.one(&[CableShape::Straight, CableShape::Angled, CableShape::Curved]),
            combed: dice.is(),
        })
        .with_labels(LabelSettings {
            ports: dice.is(),
            vlans: dice.one(&[VlanLabels::Hidden, VlanLabels::Modes, VlanLabels::All]),
            addresses: dice.is(),
            bundle_speeds: dice.is(),
            compact: dice.is(),
        });
    let routes = dice.routes(&document);
    (dice.drawn(document), routes)
}
