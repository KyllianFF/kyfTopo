//! L'onglet « Ports » : la liste des ports d'un équipement, et celui que l'on y déplie.

use super::aggregate::port_notes;
use super::socket::{is_socket, plain_name};
use super::{MODES, NamedVlan, PortVlan, device_named, port_named, quoted, voice, whole_port_name};
use crate::review::{VlanSet, voice};
use crate::texts::{Notice, count, plain};
use kyf_edit::{PortBlock, PortChoice, PortUse, port_use, vlan_owner};
use kyf_layout::tint;
use kyf_model::{
    Aggregate, Color, Document, Interface, ObjectId, PortMode, PortVlans, Speed, VlanId, VlanList, fold,
    one_line,
};
use kyf_scene::Token;
use std::collections::{HashMap, HashSet};

/// À la place d'une valeur absente.
pub const ABSENT: &str = "—";
/// La case qui choisit tout ce que le filtre montre.
pub const ALL_PORTS: &str = "Tous les ports";
/// La façade, pour le lecteur d'écran.
pub const FRONT: &str = "Façade";
/// À sa place, quand elle remplirait le tiroir.
pub const NO_FRONT: &str = "Trop de ports pour une façade.";
/// Le bouton qui ajoute un port.
pub const ADD_PORT: &str = "Ajouter un port";
/// Pourquoi il est gris.
pub const TOO_MANY_PORTS: &str = "Un équipement a 4\u{202f}096 ports au plus.";
/// Celui qui en retire un.
pub const REMOVE_PORT: &str = "Retirer le port";
/// Les boutons des ports choisis, et leur croix.
pub const ACCESS_FOR: &str = "Accès VLAN…";
/// Voir [`ACCESS_FOR`].
pub const TRUNK_FOR: &str = "Trunk…";
/// Voir [`ACCESS_FOR`].
pub const UNCHECK: &str = "Ne plus choisir ces ports";
/// Écrit ce qui est tapé pour les ports choisis.
pub const APPLY: &str = "Appliquer";
/// Coupe un port, ou le rétablit.
pub const DISABLE: &str = "Désactiver";
/// Voir [`DISABLE`].
pub const ENABLE: &str = "Activer";
/// Le choix du mode.
pub const MODE: &str = "Mode";
/// Un port coupé.
pub const DISABLED: &str = "désactivé";
/// Devant le numéro d'un VLAN voix, dans une ligne.
pub const WITH_VOICE: &str = "· voix";
/// Ce que le choix des ports à montrer dit au lecteur d'écran.
pub const SHOWN_PORTS: &str = "Ports montrés";
/// Les quatre états d'une case, dans la légende de la façade.
pub const LEGEND: [&str; 4] = ["Accès", "Trunk", "Libre", "Désactivé"];
/// Le premier, si un port relié n'a pas de mode : « Accès » serait faux.
pub const WIRED: &str = "Relié";
/// L'exemple en gris d'une liste de VLAN.
pub const TAGGED_EXAMPLE: &str = "Exemple : 10,20,30-40";
/// L'exemple en gris d'un VLAN.
pub const ACCESS_EXAMPLE: &str = "Exemple : 10";
/// Le bouton qui déclare un VLAN, et le choix de sa couleur.
pub const DECLARE: &str = "Déclarer";
/// Voir [`DECLARE`].
pub const COLOR: &str = "Couleur";
/// Les couleurs proposées pour un VLAN, et leur nom.
pub const COLORS: [(Color, &str); 7] = [
    (Color([0x1f, 0x62, 0xb0]), "Bleu"),
    (Color([0x6a, 0x3f, 0xb0]), "Violet"),
    (Color([0xa3, 0x5a, 0x00]), "Orange"),
    (Color([0x16, 0x7a, 0x5a]), "Vert"),
    (Color([0xc0, 0x39, 0x2b]), "Rouge"),
    (Color([0xb7, 0x95, 0x0b]), "Olive"),
    (Color([0x4b, 0x55, 0x63]), "Gris"),
];

/// Un autre bout de câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Towards {
    /// Son équipement.
    pub device: ObjectId,
    /// Le nom de celui-ci.
    pub name: String,
    /// Son port. Vide si le câble n'en dit pas, ou s'il a le nom de l'équipement.
    pub port: String,
    /// « FW-1 · x1 ».
    pub text: String,
}

/// Les ports que la liste montre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    /// Tous.
    #[default]
    All,
    /// Ceux qui ont un câble.
    Wired,
    /// Ceux qui attendent un câble : ni relié, ni désactivé, ni dans un agrégat.
    Free,
}

impl Shown {
    /// Chacun, et son nom.
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::All, "Tous"),
        (Self::Wired, "Reliés"),
        (Self::Free, "Libres"),
    ];

    /// Vrai si ce port en est.
    pub fn takes(self, line: &PortLine) -> bool {
        match self {
            Self::All => true,
            Self::Wired => line.is_wired,
            Self::Free => line.is_spare,
        }
    }

    /// Ce qui se dit quand aucun port n'y est. `is_filtered` : un texte filtre aussi.
    pub fn nothing(self, is_filtered: bool) -> &'static str {
        match self {
            Self::Wired if !is_filtered => "Aucun port relié.",
            Self::Free if !is_filtered => "Aucun port libre.",
            _ => super::NO_PORT_FOUND,
        }
    }
}

/// Un port dans la liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortLine {
    /// Le port.
    pub id: ObjectId,
    /// Son nom, entier.
    pub name: String,
    /// Le mode qui compte : celui de son agrégat s'il en a un.
    pub mode: Option<PortMode>,
    /// Ses VLAN, comme sur le plan : « 10 », « 10,20 », ou « U 99 · T 10,20 ». Vide sans VLAN.
    pub vlans: String,
    /// En accès, son VLAN ; puis son VLAN voix.
    pub access: [Option<VlanId>; 2],
    /// Le nom de son agrégat.
    pub bundle: Option<String>,
    /// Son débit, en court : « 10G ». Vide s'il n'est pas dit.
    pub speed: String,
    /// Les autres bouts de ses câbles.
    pub towards: Vec<Towards>,
    /// Ce qu'il est : « libre », « relié », « agrégat Po1 »…
    pub state: String,
    /// Un câble y est, ici ou sur une autre page.
    pub is_wired: bool,
    /// Ni câble, ni agrégat : il se branche à ce que l'on veut.
    pub is_free: bool,
    /// Il compte parmi les ports libres : une prise à qui il ne manque qu'un câble.
    pub is_spare: bool,
    /// Il est coupé.
    pub is_disabled: bool,
    /// Il a une prise sur l'appareil : sa place est sur la façade. Un VLAN, une boucle ou un tunnel n'en a pas.
    pub is_socket: bool,
    /// Ce que le filtre cherche dans ses mots, puis dans ses VLAN.
    words: Vec<String>,
    ranges: Vec<(u16, u16)>,
    /// Un trunk ou un port hybride à qui personne n'a écrit de liste : rien ne dit ce qu'il porte.
    is_silent: bool,
    /// Sa liste est trop longue pour nommer ses VLAN : « tous », ou `2-1001`. Son VLAN sans étiquette, lui, est nommé.
    is_open: bool,
    /// Il les porte vraiment tous.
    is_whole: bool,
    untagged: Option<VlanId>,
}

impl PortLine {
    /// Ce qui s'écrit sous « Relié à » : l'autre bout, ou ce qui tient lieu de câble. Le nombre : combien d'autres bouts en plus.
    pub fn link(&self) -> (&str, usize) {
        match &*self.towards {
            [first, more @ ..] => (&first.text, more.len()),
            [] if self.is_free => (ABSENT, 0),
            [] => (&self.state, 0),
        }
    }

    /// Ce qui tient lieu de câble dans une ligne : « Libre », « Désactivé », « Agrégat Po1 », « Wi-Fi · désactivé ». Une interface sans prise
    /// n'a rien à dire.
    pub fn without_cable(&self) -> String {
        let mut text = match (self.is_spare, self.is_free, self.is_disabled) {
            (true, ..) => self.state.clone(),
            (_, true, true) => DISABLED.to_owned(),
            (_, true, false) => return ABSENT.to_owned(),
            (_, false, true) => format!("{} · {DISABLED}", self.state),
            (_, false, false) => self.state.clone(),
        };
        if let Some(first) = text.chars().next() {
            let upper: String = first.to_uppercase().collect();
            text.replace_range(..first.len_utf8(), &upper);
        }
        text
    }

    /// Le nom de son mode, vide s'il n'en a pas.
    pub fn mode_name(&self) -> &'static str {
        mode_name(self.mode)
    }

    /// Ce qu'en dit le lecteur d'écran : « Port 1/1, relié à FW-1 · x1, Trunk, VLAN 10,20, 10G ».
    pub fn spoken(&self) -> String {
        let link = match &*self.towards {
            [] => self.state.clone(),
            [first] => format!("relié à {}", first.text),
            [first, more @ ..] => format!("relié à {} et {}", first.text, count(more.len())),
        };
        let off = if self.is_disabled { DISABLED } else { "" };
        let vlans = match &*self.vlans {
            "" => String::new(),
            vlans => format!("VLAN {vlans}"),
        };
        let parts = [&*link, off, self.mode_name(), &*vlans, &*self.speed];
        let parts = parts.into_iter().filter(|part| !part.is_empty());
        let mut text = format!("Port {}", self.name);
        for part in parts {
            text.push_str(", ");
            text.push_str(part);
        }
        text
    }

    /// Vrai s'il porte ce VLAN : en accès, sans étiquette, dans sa liste ou en voix.
    pub fn carries(&self, vlan: VlanId) -> bool {
        self.holds(vlan.number())
    }

    /// Vrai s'il nomme ce VLAN : « tous » ou une très longue plage n'en nomme aucun. C'est ce que compte l'onglet « Réseau ».
    fn names(&self, vlan: VlanId) -> bool {
        self.untagged == Some(vlan) || !self.is_open && self.carries(vlan)
    }

    fn holds(&self, number: u16) -> bool {
        let mut ranges = self.ranges.iter();
        ranges.any(|(first, last)| (*first..=*last).contains(&number))
    }

    /// Vrai si ce que l'on tape est dans son nom, son mode, son état ou l'autre bout de son câble ; ou si c'est un VLAN qu'il porte.
    /// « vlan 10 » ne cherche que les VLAN.
    pub fn matches(&self, text: &str) -> bool {
        let text = fold(text.trim());
        let carries = |text: &str| {
            let number: Option<u16> = text.parse().ok();
            number.is_some_and(|number| self.holds(number))
        };
        match text.strip_prefix("vlan").map(str::trim_start) {
            Some("") => !self.ranges.is_empty(),
            Some(number) => carries(number),
            None => carries(&text) || self.words.iter().any(|word| word.contains(&text)),
        }
    }
}

/// Les ports d'un équipement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PortList {
    /// Dans l'ordre du menu des ports : 1/2 vient avant 1/10.
    pub lines: Vec<PortLine>,
    /// « 23 libres · 5 trunks · 1 désactivé ».
    pub summary: String,
    /// Les VLAN que le schéma déclare : leur nom et leur couleur.
    pub vlans: HashMap<VlanId, (String, Option<Color>)>,
}

impl PortList {
    /// « VLAN 30 Serveurs ».
    pub fn vlan_named(&self, vlan: VlanId) -> String {
        let name = self.vlans.get(&vlan).map_or("", |(name, _)| name);
        format!("VLAN {vlan} {name}").trim_end().to_owned()
    }

    /// Ce VLAN, comme le montre l'onglet « Réseau ». `ports` : combien le portent.
    pub fn vlan(&self, number: VlanId, ports: usize) -> PortVlan {
        let known = self.vlans.get(&number);
        PortVlan {
            number,
            name: known.map(|(name, _)| name.clone()),
            shade: known.and_then(|(_, color)| *color).map(shade),
            ports,
        }
    }

    /// « 4 ports nomment ce VLAN, 1 autre porte tous les VLAN. » : le premier nombre est celui de l'onglet « Réseau ». Une liste `2-1001`
    /// n'est pas « tous ». `None` : tous les ports montrés le nomment.
    pub fn open_note(&self, vlan: VlanId) -> Option<String> {
        let own = self.lines.iter().filter(|line| line.carries(vlan));
        let (named, open): (Vec<_>, Vec<_>) = own.partition(|line| line.names(vlan));
        let named = match named.len() {
            0 => "Aucun port ne nomme ce VLAN".to_owned(),
            1 => "1 port nomme ce VLAN".to_owned(),
            more => format!("{} ports nomment ce VLAN", count(more)),
        };
        let whole = open.iter().filter(|line| line.is_whole).count();
        let whole = match whole {
            0 => String::new(),
            1 => ", 1 autre porte tous les VLAN".to_owned(),
            more => format!(", {} autres portent tous les VLAN", count(more)),
        };
        let wide = match open.iter().filter(|line| !line.is_whole).count() {
            0 => String::new(),
            1 => ", 1 autre le porte dans une longue plage".to_owned(),
            more => format!(", {} autres le portent dans une longue plage", count(more)),
        };
        (!open.is_empty()).then(|| format!("{named}{whole}{wide}."))
    }

    /// Les trunks et les ports hybrides sans liste, que l'on ne montre pas parmi les ports de ce VLAN : rien ne dit s'ils le portent.
    pub fn silent_note(&self, vlan: VlanId) -> Option<String> {
        let silent = self.lines.iter();
        let silent = silent.filter(|line| line.is_silent && !line.carries(vlan));
        let (trunks, hybrids): (Vec<_>, Vec<_>) = silent.partition(|line| line.mode == Some(PortMode::Trunk));
        let (trunks, hybrids) = (trunks.len(), hybrids.len());
        let trunk = match trunks {
            1 => "1 trunk".to_owned(),
            more => format!("{} trunks", count(more)),
        };
        let hybrid = match hybrids {
            1 => "1 port hybride".to_owned(),
            more => format!("{} ports hybrides", count(more)),
        };
        let who = match (trunks, hybrids) {
            (0, 0) => return None,
            (_, 0) => trunk,
            (0, _) => hybrid,
            _ => format!("{trunk} et {hybrid}"),
        };
        Some(match trunks + hybrids {
            1 => format!("{who} n'a pas de liste de VLAN : rien ne dit s'il le porte."),
            _ => format!("{who} n'ont pas de liste de VLAN : rien ne dit s'ils le portent."),
        })
    }
}

/// « VLAN 30 Serveurs : 4 ports », pour le lecteur d'écran.
pub fn vlan_shown(vlan: &str, count: usize) -> String {
    format!("{vlan} : {}", super::network::ports(count))
}

/// Le nom du bouton qui montre de nouveau les ports de tous les VLAN.
pub fn drop_vlan(vlan: VlanId) -> String {
    format!("Retirer le filtre VLAN {vlan}")
}

/// La liste des ports de cet équipement. Elle parcourt le schéma une fois, quel que soit leur nombre.
pub fn port_list(document: &Document, device: &ObjectId) -> PortList {
    let Ok(menu) = kyf_edit::ports(document, device, None, None) else {
        return PortList::default();
    };
    let owner = document.device(device);
    let own: HashMap<&ObjectId, &Interface> = owner
        .into_iter()
        .flat_map(|device| &device.interfaces)
        .map(|port| (&port.id, port))
        .collect();
    let mut bundles: HashMap<&ObjectId, &Aggregate> = HashMap::new();
    for bundle in document.aggregates().iter().filter(|one| one.device == *device) {
        for port in &bundle.members {
            bundles.entry(port).or_insert(bundle);
        }
    }
    let mut ends = far_ends(document, device);
    let names: HashSet<String> = own.values().map(|port| plain_name(port)).collect();
    let mut lines: Vec<PortLine> = menu
        .ports
        .into_iter()
        .filter_map(|choice| {
            let port = own.get(&choice.id)?;
            let towards = ends.remove(&choice.id).unwrap_or_default();
            let bundle = bundles.get(&choice.id).copied();
            Some(PortLine {
                is_socket: is_socket(port, &names),
                ..line(&choice, port, bundle, towards)
            })
        })
        .collect();
    // Un VLAN ou une boucle n'est pas une prise libre. Sans aucune prise, comme un nuage, tout compte.
    let has_sockets = lines.iter().any(|line| line.is_socket);
    for line in &mut lines {
        line.is_spare = line.is_free && !line.is_disabled && (line.is_socket || !has_sockets);
    }
    let count = |counts: &dyn Fn(&&PortLine) -> bool| lines.iter().filter(counts).count();
    let trunks = count(&|line| line.mode == Some(PortMode::Trunk));
    let free = count(&|line| line.is_spare);
    let off = count(&|line| line.is_disabled);
    let mut vlans = HashMap::new();
    for vlan in document.vlans() {
        // Deux VLAN du même numéro : le premier donne sa couleur, comme sur le plan.
        let own = vlans.entry(vlan.number);
        own.or_insert_with(|| (one_line(&vlan.name), vlan.color));
    }
    PortList {
        summary: summary(free, trunks, off),
        lines,
        vlans,
    }
}

/// Les autres bouts des câbles de cet équipement, port par port.
fn far_ends(document: &Document, device: &ObjectId) -> HashMap<ObjectId, Vec<Towards>> {
    let mut ends: HashMap<ObjectId, Vec<Towards>> = HashMap::new();
    // Deux grands switchs se touchent par des centaines de câbles : les ports d'en face ne se cherchent pas un par un.
    let mut others: HashMap<&ObjectId, HashMap<&ObjectId, &str>> = HashMap::new();
    let sides = document
        .links()
        .iter()
        .flat_map(|link| [(&link.a, &link.b), (&link.b, &link.a)]);
    for (near, far) in sides.filter(|(near, _)| near.device == *device) {
        let Some(port) = &near.interface else { continue };
        let other = document.device(&far.device);
        let ports = others.entry(&far.device).or_insert_with(|| {
            let ports = other.into_iter().flat_map(|other| &other.interfaces);
            ports.map(|port| (&port.id, &*port.name)).collect()
        });
        let name = device_named(other.map_or("", |other| &other.name));
        let port_name = far.interface.as_ref().and_then(|port| ports.get(port));
        let port_name = port_name.map(|far_port| port_named(far_port)).unwrap_or_default();
        // « Internet Internet » : le port n'apprend rien de plus.
        let port_name = Some(port_name).filter(|port| *port != name).unwrap_or_default();
        let text = if port_name.is_empty() {
            name.clone()
        } else {
            format!("{name} · {port_name}")
        };
        ends.entry(port.clone()).or_default().push(Towards {
            device: far.device.clone(),
            name,
            port: port_name,
            text,
        });
    }
    ends
}

fn line(
    choice: &PortChoice,
    port: &Interface,
    bundle: Option<&Aggregate>,
    towards: Vec<Towards>,
) -> PortLine {
    let is_wired = !towards.is_empty() || port.wired_elsewhere;
    let state = match (bundle, &choice.block) {
        _ if !towards.is_empty() => "relié".to_owned(),
        (_, Some(PortBlock::OnOtherPage)) => "vers une autre page".to_owned(),
        _ if port.wired_elsewhere => "vers une autre page".to_owned(),
        (Some(bundle), _) => format!("agrégat {}", quoted(&bundle.name)).trim_end().to_owned(),
        (None, Some(PortBlock::Radio)) => "Wi-Fi".to_owned(),
        (None, Some(PortBlock::Logical)) => "logique".to_owned(),
        (None, Some(_)) => "indisponible".to_owned(),
        (None, None) => "libre".to_owned(),
    };
    let vlans = bundle.map_or(port.vlans.as_ref(), |bundle| bundle.vlans.as_ref());
    let name = whole_port_name(&port.name);
    let mode = vlans.map(|own| own.mode);
    let is_bundled = bundle.is_some();
    let bundle = bundle.map(|bundle| one_line(&bundle.name));
    let off = port.disabled.then(|| DISABLED.to_owned());
    let words = towards.iter().map(|end| one_line(&end.text));
    let words = words.chain([name.clone(), state.clone(), mode_name(mode).to_owned()]);
    let words = words.chain(bundle.clone()).chain(off);
    let wide = vlans.and_then(tagged).map(VlanSet::new).filter(VlanSet::is_all);
    let access = vlans.filter(|own| own.mode == PortMode::Access);
    let access = access.map_or([None; 2], |own| [own.untagged, voice(own)]);
    PortLine {
        words: words
            .map(|word| fold(&word))
            .filter(|word| !word.is_empty())
            .collect(),
        ranges: vlans.map(ranges).unwrap_or_default(),
        is_open: wide.is_some(),
        is_whole: wide.zip(vlans).is_some_and(|(set, own)| set.is_whole_with(own)),
        untagged: vlans.and_then(|own| own.untagged),
        is_silent: matches!(mode, Some(PortMode::Trunk | PortMode::Hybrid))
            && vlans.and_then(tagged).is_none(),
        vlans: vlans.map(written).unwrap_or_default(),
        speed: port.speed.map(short_speed).unwrap_or_default(),
        access,
        bundle: bundle.filter(|name| !name.is_empty()),
        is_free: choice.block.is_none() && !is_wired && !is_bundled,
        is_spare: false,
        is_disabled: port.disabled,
        is_socket: true,
        id: port.id.clone(),
        name,
        mode,
        towards,
        state,
        is_wired,
    }
}

fn summary(free: usize, trunks: usize, off: usize) -> String {
    let free = match free {
        0 => "Aucun port libre".to_owned(),
        1 => "1 libre".to_owned(),
        free => format!("{} libres", count(free)),
    };
    let trunks = match trunks {
        0 => String::new(),
        1 => " · 1 trunk".to_owned(),
        trunks => format!(" · {} trunks", count(trunks)),
    };
    let off = match off {
        0 => String::new(),
        1 => " · 1 désactivé".to_owned(),
        off => format!(" · {} désactivés", count(off)),
    };
    free + &trunks + &off
}

fn mode_name(mode: Option<PortMode>) -> &'static str {
    let mut all = MODES.iter();
    mode.and_then(|_| all.find(|(one, _)| *one == mode))
        .map_or("", |(_, name)| name)
}

/// Les VLAN tagués qui comptent : aucun en accès.
fn tagged(vlans: &PortVlans) -> Option<&VlanList> {
    vlans.tagged.as_ref().filter(|_| vlans.mode != PortMode::Access)
}

fn written(vlans: &PortVlans) -> String {
    if let Some(text) = with_voice(vlans) {
        return text;
    }
    match (vlans.untagged, tagged(vlans)) {
        (None, None) => String::new(),
        (Some(untagged), None) if vlans.mode == PortMode::Access => untagged.to_string(),
        (Some(untagged), None) => format!("U {untagged}"),
        (None, Some(tagged)) => tagged.to_string(),
        (Some(untagged), Some(tagged)) => format!("U {untagged} · T {tagged}"),
    }
}

/// « U 10 · voix 30 ». `None` sans VLAN voix.
fn with_voice(vlans: &PortVlans) -> Option<String> {
    let own = format!("voix {}", voice(vlans)?);
    Some(match vlans.untagged {
        Some(untagged) => format!("U {untagged} · {own}"),
        None => own,
    })
}

/// La même chose, chaque VLAN avec sa lettre comme sur le plan : « U 10 », « T 10,20 ».
pub(super) fn signed(vlans: &PortVlans) -> String {
    if let Some(text) = with_voice(vlans) {
        return text;
    }
    match (vlans.untagged, tagged(vlans)) {
        (Some(untagged), None) => format!("U {untagged}"),
        (None, Some(tagged)) => format!("T {tagged}"),
        _ => written(vlans),
    }
}

/// Le premier et le dernier numéro de chaque morceau de ce qui compte.
fn ranges(vlans: &PortVlans) -> Vec<(u16, u16)> {
    let own = [vlans.untagged, voice(vlans)].into_iter().flatten();
    let own = own.map(|own| (own.number(), own.number()));
    // Le modèle ne donne ses plages que par écrit : « 10,20,30-40 ».
    let list = tagged(vlans).map(ToString::to_string).unwrap_or_default();
    let parts = list.split(',').filter_map(|part| {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        Some((first.parse().ok()?, last.parse().ok()?))
    });
    own.chain(parts).collect()
}

/// « 100M », « 2,5G », « 10G » : comme sur le plan.
fn short_speed(speed: Speed) -> String {
    let mbits = speed.mbits();
    if mbits < 1_000 {
        return format!("{mbits}M");
    }
    let tenths = (mbits + 50) / 100;
    let units = count((tenths / 10) as usize);
    match tenths % 10 {
        0 => format!("{units}G"),
        rest => format!("{units},{rest}G"),
    }
}

/// Un port déplié : ce qu'écrivent ses champs, et ce qu'il faut en dire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortDetails {
    /// Son nom, tel que le champ l'écrit.
    pub name: String,
    /// Un autre port de l'équipement a le même.
    pub name_note: Option<String>,
    /// Son débit en Mbit/s, ou rien.
    pub speed: String,
    /// Ce que l'on en note, ou rien.
    pub description: String,
    /// Le mode qui compte.
    pub mode: Option<PortMode>,
    /// Le VLAN non tagué, ou rien.
    pub untagged: String,
    /// Les VLAN tagués, ou rien.
    pub tagged: String,
    /// Le VLAN voix, ou rien.
    pub voice: String,
    /// Il est le même que celui du port.
    pub voice_doubt: Option<String>,
    /// Il est gardé, mais ne compte pas dans ce mode.
    pub voice_kept: Option<String>,
    /// En accès, les VLAN déclarés qu'il porte.
    pub names: Vec<NamedVlan>,
    /// À dire avant la frappe, s'il est dans un agrégat : ses VLAN sont ceux de tout l'agrégat.
    pub bundle_notes: Vec<String>,
    /// Une liste taguée qui ne compte pas en accès.
    pub tagged_note: Option<String>,
    /// Les VLAN qu'il porte et que le schéma ne déclare pas.
    pub unknown: Option<UnknownVlans>,
    /// Il est coupé.
    pub is_disabled: bool,
    /// Pourquoi il ne se retire pas ; `None` : il se retire.
    pub stays: Option<String>,
}

/// Des VLAN qu'un port porte et que le schéma ne déclare pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownVlans {
    /// Le premier : celui que l'on propose de déclarer.
    pub first: VlanId,
    /// Combien il y en a.
    pub count: usize,
}

impl UnknownVlans {
    /// « VLAN 42 : pas déclaré dans ce schéma. »
    pub fn note(&self) -> String {
        match self.count {
            0 | 1 => format!("VLAN {} : pas déclaré dans ce schéma.", self.first),
            2 => format!("VLAN {} et 1 autre : pas déclarés dans ce schéma.", self.first),
            count => format!(
                "VLAN {} et {} autres : pas déclarés dans ce schéma.",
                self.first,
                crate::texts::count(count - 1)
            ),
        }
    }

    /// Le bouton : « Déclarer le VLAN 42… ».
    pub fn offer(&self) -> String {
        format!("Déclarer le VLAN {}…", self.first)
    }
}

/// Ce que montre ce port, déplié. `None` s'il n'est plus là.
pub fn port_details(document: &Document, device: &ObjectId, id: &ObjectId) -> Option<PortDetails> {
    let ports = &document.device(device)?.interfaces;
    let port = ports.iter().find(|port| port.id == *id)?;
    let owner = vlan_owner(document, device, id);
    let vlans = owner.map_or(port.vlans.as_ref(), |owner| owner.vlans.as_ref());
    let name = one_line(&port.name);
    let same = fold(&name);
    let is_twice = !name.is_empty()
        && ports
            .iter()
            .any(|other| other.id != port.id && fold(&one_line(&other.name)) == same);
    let waits = vlans.filter(|own| own.mode == PortMode::Access);
    let waits = waits.and_then(|own| own.tagged.as_ref());
    Some(PortDetails {
        name_note: is_twice.then(|| "Un autre port a déjà ce nom.".to_owned()),
        name,
        speed: port
            .speed
            .map(|speed| speed.mbits().to_string())
            .unwrap_or_default(),
        description: port
            .details
            .as_deref()
            .map(|own| one_line(&own.description))
            .unwrap_or_default(),
        mode: vlans.map(|own| own.mode),
        untagged: text(vlans.and_then(|own| own.untagged)),
        tagged: text(vlans.and_then(|own| own.tagged.as_ref())),
        voice: text(vlans.and_then(|own| own.voice)),
        voice_doubt: vlans.and_then(voice::same),
        voice_kept: vlans.and_then(voice::kept),
        names: vlans
            .filter(|own| own.mode == PortMode::Access)
            .map(|own| voice::named(document, own.untagged, own.voice))
            .unwrap_or_default(),
        bundle_notes: port_notes(document, device, std::slice::from_ref(id)),
        tagged_note: waits.map(|list| format!("{} : ne compte pas en accès.", quoted(&list.to_string()))),
        unknown: vlans.and_then(|own| unknown(document, own)),
        is_disabled: port.disabled,
        stays: port_use(document, device, port).map(|by| stays(&by)),
    })
}

fn text(value: Option<impl ToString>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

/// Pourquoi un port ne se retire pas.
pub(super) fn stays(by: &PortUse) -> String {
    match by {
        PortUse::Cable(other) => format!(
            "Relié à {} : retirez d'abord le câble.",
            quoted(&device_named(other))
        ),
        PortUse::OtherPage => "Relié à une autre page : il ne se retire pas d'ici.".to_owned(),
        PortUse::Bundle(name) => match &*quoted(name) {
            "" => "Il est dans un agrégat : il ne se retire pas.".to_owned(),
            name => format!("Il est dans l'agrégat {name} : il ne se retire pas."),
        },
    }
}

/// Les morceaux d'une liste, sans ceux qui disent « tous ».
pub(super) fn named_ranges(list: &VlanList) -> Vec<(u16, u16)> {
    let vlans = PortVlans {
        mode: PortMode::Trunk,
        untagged: None,
        tagged: Some(list.clone()),
        voice: None,
    };
    let mut ranges = ranges(&vlans);
    ranges.retain(|(first, last)| !(*first <= 2 && *last >= 1_001));
    ranges
}

/// Une liste qui dit « tous » ne nomme aucun VLAN : rien n'est à déclarer.
fn unknown(document: &Document, vlans: &PortVlans) -> Option<UnknownVlans> {
    let ranges = ranges(vlans);
    let says_all = |(first, last): &(u16, u16)| *first <= 2 && *last >= 1_001;
    let ranges = ranges.iter().filter(|range| !says_all(range));
    let declared: HashSet<u16> = document.vlans().iter().map(|vlan| vlan.number.number()).collect();
    let mut own: Vec<u16> = ranges.flat_map(|(first, last)| *first..=*last).collect();
    own.retain(|number| !declared.contains(number));
    own.sort_unstable();
    own.dedup();
    let first = own.first().copied().and_then(VlanId::new)?;
    Some(UnknownVlans {
        first,
        count: own.len(),
    })
}

/// Le rang de la couleur à proposer pour un VLAN de plus : la première dont aucun autre n'a la teinte, sinon la moins prise.
pub fn next_color(document: &Document) -> usize {
    let used: Vec<Token> = document
        .vlans()
        .iter()
        .filter_map(|vlan| vlan.color)
        .map(tint)
        .collect();
    let count = |color: Color| used.iter().filter(|one| **one == tint(color)).count();
    let ranks = COLORS.iter().enumerate();
    ranks
        .min_by_key(|(_, (color, _))| count(*color))
        .map_or(0, |(rank, _)| rank)
}

/// La teinte que le plan donne à cette couleur : le choix la montre telle quelle.
pub fn shade(color: Color) -> Token {
    tint(color)
}

/// « 4 ports choisis, dont 1 relié », et combien le filtre en cache. Ceux qui sont reliés se disent : un réglage y coupe un câble en service.
pub fn checked(chosen: usize, wired: usize, hidden: usize) -> String {
    let mut text = match chosen {
        1 => "1 port choisi".to_owned(),
        _ => format!("{} ports choisis", count(chosen)),
    };
    match (chosen, wired) {
        (_, 0) => {}
        (1, _) => text += ", relié",
        _ => text += &format!(", dont {} relié{}", count(wired), plural(wired)),
    }
    if hidden > 0 {
        text += &format!(", {} hors du filtre", count(hidden));
    }
    text
}

/// La même chose quand la place manque, du plus long au plus court : « 4 choisis, 1 relié, 1 caché », « 1 relié sur 4, 1 caché », puis
/// « 1 relié sur 4 ».
pub fn checked_short(chosen: usize, wired: usize, hidden: usize) -> Vec<String> {
    let all = format!("{} choisi{}", count(chosen), plural(chosen));
    let hides = match hidden {
        0 => String::new(),
        _ => format!(", {} caché{}", count(hidden), plural(hidden)),
    };
    if wired == 0 {
        return vec![format!("{all}{hides}"), all];
    }
    let own = format!("{} relié{}", count(wired), plural(wired));
    let of = match chosen {
        1 => own.clone(),
        _ => format!("{own} sur {}", count(chosen)),
    };
    vec![format!("{all}, {own}{hides}"), format!("{of}{hides}"), of]
}

fn plural(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

/// Après « Retirer le port », pour le lecteur d'écran.
pub fn port_removed(name: &str) -> String {
    format!("Port {} retiré.", port_named(name))
}

/// Après « Ajouter un port ».
pub fn port_added(name: &str) -> String {
    format!("Port {} ajouté.", port_named(name))
}

/// Après « Déclarer ».
pub fn declared(number: VlanId) -> String {
    format!("VLAN {number} déclaré.")
}

/// Le port, ou son agrégat, a changé de mode parce que l'on y a écrit des VLAN. `None` : le mode est resté.
pub fn mode_notice(before: &PortDetails, after: &PortDetails) -> Option<String> {
    let what = if before.bundle_notes.is_empty() {
        "Le port"
    } else {
        "L'agrégat"
    };
    let mode = after.mode.filter(|_| before.mode != after.mode)?;
    Some(format!("{what} passe en {}.", fold_mode(mode)))
}

/// Ces ports viennent de passer en trunk : le VLAN non tagué qu'ils avaient reste, c'est celui du trunk. `None` s'ils n'en avaient pas.
pub fn untagged_notice(document: &Document, device: &ObjectId, ports: &[ObjectId]) -> Option<Notice> {
    let ports: HashSet<&ObjectId> = ports.iter().collect();
    let own = document.device(device)?.interfaces.iter();
    let own = own.filter(|port| ports.contains(&port.id)).filter_map(|port| {
        let owner = vlan_owner(document, device, &port.id);
        let vlans = owner.map_or(port.vlans.as_ref(), |owner| owner.vlans.as_ref());
        vlans?.untagged
    });
    let all: HashSet<VlanId> = own.collect();
    let first = all.iter().next()?;
    Some(plain(if all.len() == 1 {
        format!("Le VLAN {first} reste non tagué.")
    } else {
        "Chaque port garde son VLAN non tagué.".to_owned()
    }))
}

fn fold_mode(mode: PortMode) -> &'static str {
    match mode {
        PortMode::Access => "accès",
        PortMode::Trunk => "trunk",
        PortMode::Hybrid => "hybride",
    }
}
