//! Le réseau inventé : des sites posés en grille, chacun rangé par étages.

use kyf_model::{Device, Document, Link, Medium, ModelError, ObjectId, Position};
use std::collections::HashMap;

/// Écart entre deux postes voisins : un nom court y tient au plus petit zoom où il s'écrit.
const STEP: f64 = 180.0;
/// Nombre de postes côte à côte sous une paire d'accès.
const COLUMNS: usize = 8;
/// Largeur d'un groupe : une paire d'accès et ce qui en dépend.
const GROUP_WIDTH: f64 = STEP * (COLUMNS as f64 + 1.0);
const MAX_GROUPS: usize = 4;
/// Équipements d'un groupe plein : une paire d'accès, une rangée, et ce qui est derrière elle.
const SERVER_GROUP: usize = 2 + COLUMNS + 4;
const DESK_GROUP: usize = 2 + COLUMNS + 5;
/// Équipements d'un site plein, dont sept au-dessus des accès. Au-delà, un autre site est créé.
const SITE_DEVICES: usize = 7 + SERVER_GROUP + (MAX_GROUPS - 1) * DESK_GROUP;

/// Hauteur de chaque étage d'un site. Les écarts laissent passer les câbles les plus couchés au-dessus des voisins.
const EDGE: f64 = 0.0;
const INTERNET: f64 = 160.0;
const FIREWALL: f64 = 340.0;
const CORE: f64 = 560.0;
const DISTRIBUTION: f64 = 860.0;
const ACCESS: f64 = 1260.0;
const HOSTS: f64 = 1520.0;
const BEHIND: f64 = 1700.0;
const SITE_HEIGHT: f64 = 1960.0;

const SERVERS: [(&str, &str); COLUMNS] = [
    ("serveur", "SRV"),
    ("proxmox", "PVE"),
    ("serveur", "SRV"),
    ("esxi", "ESX"),
    ("hote-docker", "DOCK"),
    ("nas", "NAS"),
    ("hyper-v", "HYP"),
    ("sauvegarde", "BKP"),
];
const STORAGE: [(&str, &str); COLUMNS / 2] = [
    ("san", "SAN"),
    ("baie-stockage", "BAIE"),
    ("switch-stockage", "FC"),
    ("bibliotheque-bandes", "LTO"),
];
const DESKS: [(&str, &str); COLUMNS] = [
    ("telephone-ip", "TEL"),
    ("telephone-ip", "TEL"),
    ("point-acces", "WIFI"),
    ("telephone-ip", "TEL"),
    ("telephone-ip", "TEL"),
    ("imprimante", "IMP"),
    ("telephone-ip", "TEL"),
    ("camera-ip", "CAM"),
];
const COMPUTERS: [&str; 3] = ["pc", "portable", "client-leger"];

#[derive(Default)]
struct Builder {
    devices: Vec<Device>,
    links: Vec<Link>,
    numbers: HashMap<&'static str, usize>,
}

impl Builder {
    fn add(&mut self, kind: &str, prefix: &'static str, x: f64, y: f64) -> ObjectId {
        let number = self.numbers.entry(prefix).or_default();
        *number += 1;
        let id = ObjectId::new(format!("d{}", self.devices.len()));
        self.devices.push(Device {
            id: id.clone(),
            kind: kind.into(),
            name: format!("{prefix}-{number}"),
            position: Position { x, y },
        });
        id
    }

    /// Un ou deux équipements semblables, de part et d'autre de `x`.
    fn pair(
        &mut self,
        kind: &str,
        prefix: &'static str,
        count: usize,
        (x, half): (f64, f64),
        y: f64,
    ) -> Vec<ObjectId> {
        if count == 1 {
            return vec![self.add(kind, prefix, x, y)];
        }
        let both = vec![
            self.add(kind, prefix, x - half, y),
            self.add(kind, prefix, x + half, y),
        ];
        self.link(&both[0], &both[1], Medium::Copper);
        both
    }

    fn link(&mut self, a: &ObjectId, b: &ObjectId, medium: Medium) {
        self.links.push(Link {
            id: ObjectId::new(format!("l{}", self.links.len())),
            a: a.clone(),
            b: b.clone(),
            medium,
        });
    }

    fn mesh(&mut self, above: &[ObjectId], below: &[ObjectId], medium: Medium) {
        for a in above {
            for b in below {
                self.link(a, b, medium);
            }
        }
    }
}

/// Combien d'équipements de chaque rôle dans un site ; ce qui reste est réparti dans les groupes.
struct Plan {
    edge: usize,
    internet: usize,
    firewalls: usize,
    cores: usize,
    distributions: usize,
    groups: usize,
    /// Accès par groupe.
    access: usize,
}

impl Plan {
    fn new(count: usize, several_sites: bool) -> Self {
        let edge = usize::from(several_sites);
        // Un petit réseau n'a ni double cœur ni distribution.
        let (internet, firewalls, cores, access) = match count {
            0..=4 => (0, 0, 0, 1),
            5..=11 => (1, 1, 0, 1),
            12..=24 => (1, 1, 1, 2),
            _ => (1, 2, 2, 2),
        };
        let above = edge + internet + firewalls + cores;
        // Une distribution n'est utile qu'à partir de trois groupes.
        let distributions = |groups: usize| if groups > 2 { 2 } else { 0 };
        let room = |groups: usize| {
            let first = if cores > 0 { SERVER_GROUP } else { DESK_GROUP };
            above + distributions(groups) + first + (groups - 1) * DESK_GROUP
        };
        let groups = (1..MAX_GROUPS)
            .find(|groups| room(*groups) >= count)
            .unwrap_or(MAX_GROUPS);
        let distributions = distributions(groups);
        Self {
            edge,
            internet,
            firewalls,
            cores,
            distributions,
            groups,
            access,
        }
    }

    fn above(&self) -> usize {
        self.edge + self.internet + self.firewalls + self.cores + self.distributions
    }
}

pub fn generate(count: usize) -> Result<Document, ModelError> {
    let sites = count.div_ceil(SITE_DEVICES).max(1);
    let site_count = |site: usize| count / sites + usize::from(site < count % sites);
    let groups = Plan::new(count.div_ceil(sites), sites > 1).groups;
    let width = groups as f64 * GROUP_WIDTH;
    // La colonne de gauche est libre : la liaison entre deux rangées de sites y descend sans rien croiser.
    let pitch = width + 2.0 * STEP;
    // Une grille de sites à peu près aussi large qu'un écran.
    let columns = (1.6 * sites as f64 * SITE_HEIGHT / pitch).sqrt().round().max(1.0) as usize;

    let mut builder = Builder::default();
    let mut edges: Vec<ObjectId> = Vec::with_capacity(sites);
    for site in 0..sites {
        let origin = Position {
            x: (site % columns) as f64 * pitch,
            y: (site / columns) as f64 * SITE_HEIGHT,
        };
        let edge = add_site(&mut builder, site, site_count(site), sites > 1, origin, width);
        let Some(edge) = edge else { continue };
        // Chaque site rejoint son voisin de gauche ; le premier d'une rangée, celui du dessus.
        let neighbour = if site % columns > 0 {
            site.checked_sub(1)
        } else {
            site.checked_sub(columns)
        };
        if let Some(neighbour) = neighbour.and_then(|rank| edges.get(rank)).cloned() {
            builder.link(&neighbour, &edge, Medium::Wan);
        }
        edges.push(edge);
    }
    Document::new(
        format!("Réseau de {count} équipements"),
        builder.devices,
        builder.links,
    )
}

/// Pose un site et rend son routeur de bordure, s'il en a un.
fn add_site(
    builder: &mut Builder,
    site: usize,
    count: usize,
    several_sites: bool,
    origin: Position,
    width: f64,
) -> Option<ObjectId> {
    if count == 0 {
        return None;
    }
    let plan = Plan::new(count, several_sites);
    let own_width = plan.groups as f64 * GROUP_WIDTH;
    let center = origin.x + STEP + width / 2.0;
    let at = |level: f64| origin.y + level;

    let edge = (plan.edge > 0).then(|| builder.add("routeur", "RTR", origin.x, at(EDGE)));
    let internet = (plan.internet > 0).then(|| builder.add("internet", "Internet", center, at(INTERNET)));
    let mut above: Vec<ObjectId> = Vec::new();
    if plan.firewalls > 0 {
        let firewalls = builder.pair("pare-feu", "FW", plan.firewalls, (center, STEP), at(FIREWALL));
        builder.mesh(internet.as_slice(), &firewalls, Medium::Wan);
        if let (Some(edge), Some(first)) = (&edge, firewalls.first()) {
            builder.link(edge, first, Medium::Copper);
        }
        above = firewalls;
    }
    for (kind, prefix, number, half, level) in [
        ("switch-coeur", "COEUR", plan.cores, 1.5 * STEP, CORE),
        (
            "switch-distribution",
            "DIST",
            plan.distributions,
            own_width / 4.0,
            DISTRIBUTION,
        ),
    ] {
        if number > 0 {
            let row = builder.pair(kind, prefix, number, (center, half), at(level));
            builder.mesh(&above, &row, Medium::Fiber);
            above = row;
        }
    }

    // Un groupe est une salle serveurs, à une place qui change d'un site à l'autre.
    let server_room = (plan.cores > 0).then_some(site % plan.groups);
    let mut shares = [0; MAX_GROUPS];
    let mut left = count - plan.above().min(count);
    // Un tour de plus que la place d'un groupe ne servirait à rien : tout site tient dans ses groupes.
    for _ in 0..DESK_GROUP {
        for (group, share) in shares.iter_mut().enumerate().take(plan.groups) {
            let room = if server_room == Some(group) {
                SERVER_GROUP
            } else {
                DESK_GROUP
            };
            if left > 0 && *share < room {
                *share += 1;
                left -= 1;
            }
        }
    }
    for (group, share) in shares.into_iter().enumerate().take(plan.groups) {
        let middle = center - own_width / 2.0 + (group as f64 + 0.5) * GROUP_WIDTH;
        let servers = server_room == Some(group);
        add_group(
            builder,
            &above,
            share,
            plan.access,
            servers,
            Position {
                x: middle,
                y: origin.y,
            },
        );
    }
    edge
}

/// Pose un groupe : ses accès, puis des serveurs et leur stockage, ou des postes de travail.
fn add_group(
    builder: &mut Builder,
    above: &[ObjectId],
    count: usize,
    access: usize,
    servers: bool,
    origin: Position,
) {
    let access = access.min(count);
    if access == 0 {
        return;
    }
    let switches = builder.pair("switch", "ACC", access, (origin.x, 1.5 * STEP), origin.y + ACCESS);
    builder.mesh(above, &switches, Medium::Fiber);

    // Les rangées se remplissent ensemble : un stockage tous les deux serveurs, un ordinateur derrière chaque téléphone.
    let row = if servers { SERVERS } else { DESKS };
    let mut left = count - access;
    let mut front = 0;
    let mut behind = Vec::new();
    while left > 0 && front < COLUMNS {
        left -= 1;
        let has_follower = if servers {
            front % 2 == 1
        } else {
            row[front].0 == "telephone-ip"
        };
        if has_follower && left > 0 {
            left -= 1;
            behind.push(front);
        }
        front += 1;
    }

    let x = |column: f64| origin.x + (column - (front as f64 - 1.0) / 2.0) * STEP;
    let mut hosts = Vec::with_capacity(front);
    for (column, (kind, prefix)) in row.into_iter().enumerate().take(front) {
        let host = builder.add(kind, prefix, x(column as f64), origin.y + HOSTS);
        // Serveurs et bornes ont un câble vers chaque accès ; le reste va au plus proche.
        if servers || kind == "point-acces" {
            builder.mesh(&switches, std::slice::from_ref(&host), Medium::Copper);
        } else if let Some(switch) = switches.get(column * switches.len() / front) {
            builder.link(switch, &host, Medium::Copper);
        }
        hosts.push(host);
    }
    for (rank, column) in behind.into_iter().enumerate() {
        if servers {
            let (kind, prefix) = STORAGE[rank % STORAGE.len()];
            let storage = builder.add(kind, prefix, x(column as f64 - 0.5), origin.y + BEHIND);
            builder.mesh(&hosts[column - 1..=column], &[storage], Medium::Fiber);
        } else {
            let kind = COMPUTERS[(origin.x as usize + rank) % COMPUTERS.len()];
            let computer = builder.add(kind, "PC", x(column as f64), origin.y + BEHIND);
            builder.link(&hosts[column], &computer, Medium::Copper);
        }
    }
}
