//! Ce qui s'écrit sur les câbles et sous les équipements : le texte et la couleur, pas la place.
//!
//! Les règles sont celles de kyfRev. Un bout de câble dit son interface et son débit. Un agrégat, ou des câbles
//! parallèles, ne le disent qu'une fois, en plages. Un câble dit ses VLAN, sauf si son voisin dit déjà les mêmes.

mod names;
mod tint;

pub use tint::tint;

use crate::Layout;
use crate::cables::GroupKind;
use crate::number::{along, compare, length};
use kyf_model::{
    Aggregate, Device, Document, End, Interface, Link, ObjectId, PortMode, PortVlans, VlanId, VlanLabels,
};
use kyf_scene::{Point, Token};
use names::{Way, cut, cut_list, ranges, speed, way};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Le signe entre les deux bouts d'un câble : `1/1 — eth0`. kyfRev écrit `↔`, absent de la police livrée.
pub const BOTH_ENDS: char = '—';

/// Caractères du nom d'une interface, au bout d'un câble seul.
const MAX_PORT: usize = 22;
/// Caractères de ce qu'une étiquette dit des VLAN.
const MAX_VLAN: usize = 32;
/// Caractères d'un texte qui ne se coupe pas, comme les ports d'un agrégat : seul un fichier hostile va plus loin.
const MAX_WHOLE: usize = 400;
/// Caractères du texte entier d'une étiquette coupée, au plus. Même remarque.
const MAX_FULL: usize = 1_000;
/// Lignes d'une pile, au plus. Même remarque.
const MAX_LINES: usize = 64;
/// Le nom d'une interface qui n'en a pas.
const UNNAMED: &str = "?";

/// Ce qui s'écrit sous un équipement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceLabel<'a> {
    /// Son nom.
    pub name: &'a str,
    /// Son adresse, si le schéma les montre.
    pub address: Option<&'a str>,
}

/// Ce qui s'écrit au bout d'un câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortLabel {
    /// Une ligne ; ou une par câble pour des câbles parallèles, de haut en bas ou de gauche à droite.
    pub lines: Vec<String>,
    /// Le texte entier, s'il a été coupé.
    pub full: Option<String>,
}

/// Ce qu'un câble dit de ses VLAN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VlanLabel {
    /// Les interfaces concernées, quand des câbles parallèles n'ont pas tous les mêmes VLAN.
    pub prefix: Option<String>,
    /// `Trunk · T 20,99`, `Access · U 30`.
    pub text: String,
    /// Le même sans son mode, pour un plan vu de loin : `T 20,99`, `U 30`.
    pub short: String,
    /// Le texte entier, si l'un des deux a été coupé.
    pub full: Option<String>,
    /// La teinte du VLAN d'un câble en accès. Un trunk n'en a pas.
    pub color: Option<Token>,
    /// Sa place parmi celles des mêmes câbles parallèles, de haut en bas ou de gauche à droite. `None` si elle est seule.
    pub stacked: Option<usize>,
    /// Les câbles parallèles pour lesquels elle parle, dans [`Layout::cables`]. Vide si elle ne parle que pour le sien.
    pub cables: Vec<usize>,
    /// Vrai si elle demande que l'on s'y arrête : voir [`Sign::alert`].
    pub alert: bool,
}

impl VlanLabel {
    /// Toute la ligne : `1/1–2 : Trunk · T 20,99`, ou sa version courte.
    pub fn line(&self, short: bool) -> String {
        let text = if short { &self.short } else { &self.text };
        match &self.prefix {
            Some(prefix) => format!("{prefix} : {text}"),
            None => text.clone(),
        }
    }
}

/// Les étiquettes d'un câble. Celles d'un groupe sont portées par l'un de ses câbles, une seule fois.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CableLabels {
    /// Au premier bout, puis au second.
    pub ports: [Option<PortLabel>; 2],
    /// Au milieu.
    pub vlan: Option<VlanLabel>,
    /// Le groupe pour lequel elles parlent, dans [`Layout::groups`]. `None` si le câble ne parle que pour lui.
    pub group: Option<usize>,
    /// Les câbles parallèles dont `ports` donne les bouts, dans [`Layout::cables`]. Vide si ce n'est que le sien.
    pub cables: Vec<usize>,
    /// Vrai si l'un de ses bouts dit un débit.
    pub says_speed: bool,
}

/// Ce qu'un câble dit du seul VLAN que l'on suit : « T 30 ».
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sign {
    /// De près : « T 30 », ou « T 30, côté SW-Core seulement ».
    pub text: String,
    /// De loin.
    pub short: String,
    /// Le texte entier, si `text` l'abrège.
    pub full: Option<String>,
    /// La teinte du VLAN, s'il en a une.
    pub color: Option<Token>,
    /// Vrai s'il ne passe que d'un côté.
    pub alert: bool,
}

/// Ce que dit chaque câble du VLAN suivi, par son identifiant. Les autres ne disent rien de leurs VLAN.
pub type Signs = HashMap<ObjectId, Arc<Sign>>;

/// Ce qu'une étiquette garde d'un texte sur les VLAN, comme `Trunk · U 1 · T 10,20`, et vrai s'il a fallu le couper.
pub fn cut_vlans(text: String) -> (String, bool) {
    cut_list(text, MAX_VLAN)
}

/// Le nom et l'adresse d'un équipement de ce document.
pub fn device_label<'a>(document: &Document, device: &'a Device) -> DeviceLabel<'a> {
    let addresses = document.labels().addresses;
    DeviceLabel {
        name: &device.name,
        address: device.shown_address().filter(|_| addresses),
    }
}

/// Les étiquettes de chaque câble, dans l'ordre de [`Layout::cables`]. `layout` est le tracé de ce document : l'ordre où
/// l'on voit des câbles parallèles décide de leurs textes.
pub fn cable_labels(document: &Document, layout: &Layout) -> Vec<CableLabels> {
    cable_labels_of(document, layout, None)
}

/// Les mêmes, réduites au VLAN que l'on suit s'il y en a un. Les ports et les débits n'y changent pas.
pub fn cable_labels_of(document: &Document, layout: &Layout, signs: Option<&Signs>) -> Vec<CableLabels> {
    let reader = Reader {
        signs,
        ..Reader::new(document)
    };
    let links = document.links();
    let cables: Vec<(&Link, &[Point])> = layout
        .cables
        .iter()
        .filter_map(|cable| Some((links.get(cable.link)?, cable.trace.as_slice())))
        .collect();
    let mut drafts = reader.drafts(&cables);
    for (rank, group) in layout.groups.iter().enumerate() {
        let members = || group.cables.iter().copied().filter(|cable| *cable < cables.len());
        match group.kind {
            GroupKind::Aggregate => {
                let members: Vec<usize> = members().collect();
                reader.write_aggregate(&mut drafts, &cables, rank, &members);
            }
            GroupKind::Parallel if reader.document.labels().ports => {
                // Un câble qui a choisi ce qu'il montre garde ses étiquettes.
                let (own, members): (Vec<usize>, Vec<usize>) =
                    members().partition(|cable| cables[*cable].0.shows_ports.is_some());
                if members.len() > 1 {
                    reader.write_parallels(&mut drafts, &cables, rank, layout.axis(group), &members);
                    for cable in own {
                        if let Some(vlan) = reader.own_vlan(cables[cable].0) {
                            drafts[cable].vlan = Some((vlan, None));
                        }
                    }
                }
            }
            GroupKind::Parallel => {}
        }
    }
    drafts.into_iter().map(Draft::finish).collect()
}

/// Ce qu'un câble dit de ses VLAN, même quand les réglages du schéma le cachent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CableVlans {
    /// Son étiquette la plus complète : `Trunk · U 99 · T 10,20`. `None` sans aucun VLAN.
    pub text: Option<String>,
    /// Vrai pour chaque bout dont le port, ou l'agrégat, a des VLAN.
    pub ends: [bool; 2],
}

/// Les VLAN de ce câble.
pub fn cable_vlans(document: &Document, link: &Link) -> CableVlans {
    let reader = Reader::new(document);
    let ends = [&link.a, &link.b].map(|end| reader.vlan_text(reader.vlans(end)?));
    let has = ends.each_ref().map(Option::is_some);
    let text = reader
        .mode_text(link)
        .or_else(|| ends.into_iter().flatten().next());
    CableVlans {
        text: text.map(|text| format!("{} {}", text.mode, text.rest)),
        ends: has,
    }
}

/// Ce qu'écrit de ses VLAN chaque câble de ce document, par son rang, sans regarder ses voisins. `signs` : voir [`cable_labels_of`].
pub fn leaving_vlans<'a>(
    document: &'a Document,
    signs: Option<&'a Signs>,
) -> impl Fn(usize) -> Option<VlanLabel> {
    let reader = Reader {
        signs,
        ..Reader::new(document)
    };
    move |rank| {
        let text = reader.own_vlan(document.links().get(rank)?)?;
        Some(text.finish(None, None, Vec::new()))
    }
}

/// Les étiquettes d'un câble, avant d'être mises en forme.
#[derive(Default)]
struct Draft {
    /// Les lignes de chaque bout. `None` si ce câble ne montre pas ses interfaces.
    ports: Option<[Option<Vec<String>>; 2]>,
    /// Son débit, en court.
    speed: Option<String>,
    /// Combien de câbles ont ce débit, à écrire devant lui.
    times: Option<usize>,
    /// Ses VLAN et leur préfixe.
    vlan: Option<(VlanText, Option<String>)>,
    stacked: Option<usize>,
    group: Option<usize>,
    /// Les câbles parallèles dont il donne les bouts, et ceux dont il donne les VLAN.
    cables: [Vec<usize>; 2],
    /// Vrai si le nom de ses ports ne se coupe pas.
    whole: bool,
}

/// Ce qu'un câble dit de ses VLAN, en deux parties : l'une des deux peut être vide, jamais les deux.
#[derive(Clone, PartialEq, Eq, Hash)]
struct VlanText {
    mode: &'static str,
    rest: String,
    color: Option<Token>,
    /// Ce qu'il dit du VLAN suivi. Il remplace tout le reste.
    sign: Option<Arc<Sign>>,
}

impl VlanText {
    fn new(mode: &'static str, rest: String) -> Self {
        Self {
            mode,
            rest,
            color: None,
            sign: None,
        }
    }

    fn is_same_text(&self, other: &Self) -> bool {
        self.mode == other.mode && self.rest == other.rest
    }

    fn finish(self, prefix: Option<String>, stacked: Option<usize>, cables: Vec<usize>) -> VlanLabel {
        let prefix = prefix.map(|prefix| cut(prefix, MAX_WHOLE).0);
        if let Some(sign) = self.sign {
            return VlanLabel {
                prefix,
                text: sign.text.clone(),
                short: sign.short.clone(),
                full: sign.full.clone(),
                color: self.color,
                stacked,
                cables,
                alert: sign.alert,
            };
        }
        let whole = [self.mode, &self.rest];
        let whole: Vec<&str> = whole.into_iter().filter(|part| !part.is_empty()).collect();
        let (text, was_cut) = cut_vlans(whole.join(" · "));
        let short = if self.rest.is_empty() {
            text.clone()
        } else {
            cut_vlans(self.rest.clone()).0
        };
        VlanLabel {
            prefix,
            full: was_cut.then(|| cut_list(whole.join(" · "), MAX_FULL).0),
            text,
            short,
            color: self.color,
            stacked,
            cables,
            alert: false,
        }
    }
}

impl Draft {
    fn finish(self) -> CableLabels {
        let speed = self.speed;
        let [cables, vlan_cables] = self.cables;
        let finish = |lines: Vec<String>| -> PortLabel {
            let most = if self.whole { MAX_WHOLE } else { MAX_PORT };
            let alone = lines.len() == 1;
            let after = match (&speed, self.times.filter(|_| alone)) {
                (Some(speed), Some(times)) => format!(" · {times}×{speed}"),
                (Some(speed), None) => format!(" · {speed}"),
                (None, _) => String::new(),
            };
            let too_many = lines.len() > MAX_LINES;
            let mut full = None;
            let mut lines: Vec<String> = lines
                .into_iter()
                .take(MAX_LINES)
                .map(|line| {
                    let (short, was_cut) = cut(line.clone(), most);
                    if was_cut && alone {
                        full = Some(line + &after);
                    }
                    short + &after
                })
                .collect();
            if too_many {
                lines.push("…".to_owned());
            }
            PortLabel { lines, full }
        };
        let ports = self.ports.unwrap_or_default();
        CableLabels {
            says_speed: speed.is_some() && ports.iter().any(Option::is_some),
            ports: ports.map(|end| end.map(finish)),
            vlan: self
                .vlan
                .map(|(text, prefix)| text.finish(prefix, self.stacked, vlan_cables)),
            group: self.group,
            cables,
        }
    }
}

/// Une interface dans tout le document : son équipement, et son identifiant dans l'équipement.
type PortKey<'a> = (&'a ObjectId, &'a ObjectId);

/// Retrouve les interfaces et les agrégats d'un document.
struct Reader<'a> {
    document: &'a Document,
    ports: HashMap<PortKey<'a>, &'a Interface>,
    owners: HashMap<PortKey<'a>, &'a Aggregate>,
    /// La teinte de chaque VLAN déclaré. Le premier d'un même numéro compte.
    colors: HashMap<VlanId, Option<Token>>,
    /// Ce que dit chaque câble du VLAN suivi.
    signs: Option<&'a Signs>,
}

fn port_key(end: &End) -> Option<PortKey<'_>> {
    Some((&end.device, end.interface.as_ref()?))
}

/// Le VLAN voix d'un port d'accès, s'il n'est pas le même que le sien. Ailleurs il est gardé sans compter.
fn voice(vlans: &PortVlans) -> Option<VlanId> {
    let is_access = vlans.mode == PortMode::Access;
    vlans
        .voice
        .filter(|voice| is_access && vlans.untagged != Some(*voice))
}

fn with_voice(text: String, vlans: &PortVlans) -> String {
    match voice(vlans) {
        Some(voice) => format!("{text} · voix {voice}"),
        None => text,
    }
}

fn is_trunk(vlans: Option<&PortVlans>) -> bool {
    vlans.is_some_and(|vlans| vlans.mode == PortMode::Trunk)
}

impl<'a> Reader<'a> {
    fn new(document: &'a Document) -> Self {
        let ports = document.devices().iter().flat_map(|device| {
            let ports = device.interfaces.iter();
            ports.map(|port| ((&device.id, &port.id), port))
        });
        let mut owners = HashMap::new();
        for aggregate in document.aggregates() {
            for member in &aggregate.members {
                owners.entry((&aggregate.device, member)).or_insert(aggregate);
            }
        }
        let mut colors = HashMap::new();
        for vlan in document.vlans() {
            colors.entry(vlan.number).or_insert(vlan.color.map(tint));
        }
        Self {
            document,
            ports: ports.collect(),
            owners,
            colors,
            signs: None,
        }
    }

    fn port(&self, end: &'a End) -> Option<&'a Interface> {
        self.ports.get(&port_key(end)?).copied()
    }

    /// Le nom d'une interface. `None` si elle n'existe pas.
    fn name(&self, end: &'a End) -> Option<&'a str> {
        self.port(end).map(shown_name)
    }

    /// Un port peut vraiment s'appeler « ? » : c'est le nom vide qui compte.
    fn is_named(&self, end: &'a End) -> bool {
        self.port(end).is_some_and(|port| !port.name.is_empty())
    }

    fn aggregate(&self, end: &'a End) -> Option<&'a Aggregate> {
        self.owners.get(&port_key(end)?).copied()
    }

    /// Les VLAN d'un bout : ceux de son agrégat s'il en a un, sinon ceux de son interface.
    fn vlans(&self, end: &'a End) -> Option<&'a PortVlans> {
        match self.aggregate(end) {
            Some(aggregate) => aggregate.vlans.as_ref(),
            None => self.port(end)?.vlans.as_ref(),
        }
    }

    /// Un agrégat et ses interfaces : `Po12 (G1/0/1–4)`.
    fn aggregate_text(&self, end: &'a End) -> Option<String> {
        let aggregate = self.aggregate(end)?;
        let members = aggregate.members.iter();
        let ports = members.filter_map(|member| self.ports.get(&(&aggregate.device, member)));
        let names = ranges(ports.map(|port| shown_name(port)));
        let text = if names.is_empty() {
            aggregate.name.clone()
        } else {
            format!("{} ({names})", aggregate.name)
        };
        // Tout de suite : chaque câble d'un gros agrégat le redemande.
        Some(cut(text, MAX_WHOLE).0)
    }

    /// Le débit d'un câble : le sien, sinon celui du plus lent de ses ports.
    fn speed(&self, link: &'a Link) -> Option<String> {
        let slowest = || {
            let ports = [&link.a, &link.b].into_iter();
            ports.filter_map(|end| self.port(end)?.speed).min()
        };
        link.speed.or_else(slowest).map(speed)
    }

    /// `VLAN 10`, `T 20,30`, `U 10 · T 20,30`. `None` sans aucun VLAN.
    fn vlan_text(&self, vlans: &PortVlans) -> Option<VlanText> {
        let tagged = vlans.tagged.as_ref().filter(|_| vlans.mode != PortMode::Access);
        match (vlans.untagged, tagged) {
            (None, None) => voice(vlans).map(|voice| VlanText::new("", format!("VLAN voix {voice}"))),
            (Some(untagged), None) => Some(VlanText {
                color: self.colors.get(&untagged).copied().flatten(),
                ..VlanText::new("", with_voice(format!("VLAN {untagged}"), vlans))
            }),
            (None, Some(tagged)) => Some(VlanText::new("", format!("T {tagged}"))),
            (Some(untagged), Some(tagged)) => Some(VlanText::new("", format!("U {untagged} · T {tagged}"))),
        }
    }

    /// Ce qu'un câble dit de son mode : les deux bouts sont en trunk, ou aucun ne l'est et l'un a son VLAN d'accès.
    fn mode_text(&self, link: &'a Link) -> Option<VlanText> {
        if let Some(signs) = self.signs {
            let sign = signs.get(&link.id)?;
            return Some(VlanText {
                color: sign.color,
                sign: Some(Arc::clone(sign)),
                ..VlanText::new("", sign.text.clone())
            });
        }
        let ends = [self.vlans(&link.a), self.vlans(&link.b)];
        if ends.into_iter().all(is_trunk) {
            let vlans = ends.into_iter().flatten().find_map(|vlans| {
                let untagged = vlans.untagged.map(|untagged| format!("U {untagged}"));
                let tagged = vlans.tagged.as_ref().map(|tagged| format!("T {tagged}"));
                let parts: Vec<String> = untagged.into_iter().chain(tagged).collect();
                (!parts.is_empty()).then(|| parts.join(" · "))
            });
            return Some(VlanText::new("Trunk", vlans.unwrap_or_default()));
        }
        let mut ends = ends.into_iter().flatten();
        if ends.clone().any(|vlans| vlans.mode != PortMode::Access) {
            return None;
        }
        let vlan = ends.clone().find_map(|vlans| vlans.untagged);
        // Celui du téléphone se dit après, et ne change pas la couleur : elle est au VLAN du port.
        let voice = ends.find_map(voice).map(|voice| format!("voix {voice}"));
        let parts: Vec<String> = vlan
            .map(|vlan| format!("U {vlan}"))
            .into_iter()
            .chain(voice)
            .collect();
        (!parts.is_empty()).then(|| VlanText {
            color: vlan.and_then(|vlan| self.colors.get(&vlan).copied().flatten()),
            ..VlanText::new("Access", parts.join(" · "))
        })
    }

    /// Ce qu'un câble écrit de ses VLAN, si `mode` est ce qu'il dit de son mode, ou ce qu'un voisin dit déjà pour lui.
    fn written_vlan(&self, link: &'a Link, mode: Option<VlanText>) -> Option<VlanText> {
        // Le VLAN suivi se dit toujours, même sur un plan qui cache les siens.
        if self.signs.is_some() {
            return mode;
        }
        let settings = self.document.labels();
        let mode_shown = settings.vlans != VlanLabels::Hidden;
        if settings.compact {
            let aggregates = [self.aggregate(&link.a), self.aggregate(&link.b)];
            let is_trunk = [&link.a, &link.b]
                .into_iter()
                .all(|end| is_trunk(self.vlans(end)));
            if aggregates == [None, None] && !(is_trunk && mode.is_some()) {
                return None;
            }
            let mut names: Vec<&str> = aggregates
                .into_iter()
                .flatten()
                .map(|one| one.name.as_str())
                .collect();
            names.dedup();
            let mut text = VlanText::new("", names.join(&format!(" {BOTH_ENDS} ")));
            if is_trunk && mode_shown {
                if text.rest.is_empty() {
                    text.mode = "Trunk";
                } else {
                    text.rest.push_str(" · Trunk");
                }
            }
            return Some(text);
        }
        if self.mode_text(link).is_some() {
            return mode;
        }
        let ends = (settings.vlans == VlanLabels::All).then_some([&link.a, &link.b]);
        ends?.into_iter().find_map(|end| self.vlan_text(self.vlans(end)?))
    }

    /// Ce qu'un câble écrit de ses VLAN, sans regarder ses voisins.
    fn own_vlan(&self, link: &'a Link) -> Option<VlanText> {
        let shown = self.signs.is_some() || self.document.labels().vlans != VlanLabels::Hidden;
        self.written_vlan(link, shown.then(|| self.mode_text(link)).flatten())
    }

    /// Chaque câble pour lui-même. Entre deux mêmes équipements, des câbles qui disent tous la même chose ne le disent
    /// qu'une fois ; une interface qui a plusieurs câbles n'a qu'une étiquette.
    fn drafts(&self, cables: &[(&'a Link, &[Point])]) -> Vec<Draft> {
        let settings = self.document.labels();
        let mut modes: Vec<Option<VlanText>> = cables.iter().map(|(link, _)| self.mode_text(link)).collect();
        // Le premier câble de chaque paire, et si les suivants disent comme lui.
        let mut pairs: HashMap<PortKey, (usize, bool)> = HashMap::new();
        let pair = |link: &'a Link| {
            let (a, b) = (&link.a.device, &link.b.device);
            if a <= b { (a, b) } else { (b, a) }
        };
        let is_plain =
            |link: &'a Link| self.aggregate(&link.a).is_none() && self.aggregate(&link.b).is_none();
        for (rank, (link, _)) in cables.iter().enumerate() {
            if let Some(mode) = modes[rank].as_ref().filter(|_| is_plain(link)) {
                let (first, same) = pairs.entry(pair(link)).or_insert((rank, true));
                *same &= modes[*first]
                    .as_ref()
                    .is_some_and(|first| first.is_same_text(mode));
            }
        }
        for (rank, (link, _)) in cables.iter().enumerate() {
            let repeats = || {
                pairs
                    .get(&pair(link))
                    .is_some_and(|(first, same)| *same && *first != rank)
            };
            let is_hidden = self.signs.is_none() && settings.vlans == VlanLabels::Hidden;
            if is_hidden || (is_plain(link) && repeats()) {
                modes[rank] = None;
            }
        }

        let mut named: HashSet<PortKey> = HashSet::new();
        let mut write = |link: &'a Link, mode: Option<VlanText>| {
            let shows_ports = link.shows_ports.unwrap_or(settings.ports && !settings.compact);
            let speed = self.speed(link).filter(|_| shows_ports);
            let mut port = |end: &'a End| {
                let is_new = port_key(end).is_some_and(|key| named.insert(key));
                let text = is_new.then(|| {
                    // Un port sans nom ne s'écrit que pour porter le débit.
                    let is_useful = speed.is_some() || self.is_named(end);
                    let own = || self.name(end).filter(|_| is_useful).map(str::to_owned);
                    self.aggregate_text(end).or_else(own)
                });
                text.flatten().map(|text| vec![text])
            };
            Draft {
                ports: shows_ports.then(|| [port(&link.a), port(&link.b)]),
                speed,
                vlan: self.written_vlan(link, mode).map(|text| (text, None)),
                ..Draft::default()
            }
        };
        cables
            .iter()
            .zip(modes)
            .map(|((link, _), mode)| write(link, mode))
            .collect()
    }

    /// Les étiquettes d'un agrégat, toutes sur son premier câble.
    fn write_aggregate(
        &self,
        drafts: &mut [Draft],
        cables: &[(&'a Link, &[Point])],
        group: usize,
        members: &[usize],
    ) {
        let [first, others @ ..] = members else { return };
        let link = cables[*first].0;
        for member in members {
            drafts[*member].group = Some(group);
            drafts[*member].whole = true;
        }
        // Un câble seul vaut pour toutes les interfaces de son agrégat.
        let strands = if others.is_empty() {
            let ends = [&link.a, &link.b].into_iter();
            let counts = ends.filter_map(|end| Some(self.aggregate(end)?.members.len()));
            counts.max().unwrap_or(1)
        } else {
            members.len()
        };
        self.count_speeds(drafts, members, strands);
        let has_speed = drafts[*first].speed.is_some();
        // Ce que dit le bout sans agrégat. Un « ? » n'y est que pour porter le débit, ou parmi d'autres noms.
        let side = |device: &'a ObjectId| {
            let ends = members.iter().map(move |member| {
                let link = cables[*member].0;
                if link.a.device == *device {
                    &link.a
                } else {
                    &link.b
                }
            });
            let says = has_speed || ends.clone().any(|end| self.is_named(end));
            ranges(ends.filter(|_| says).filter_map(|end| self.name(end)))
        };
        if !others.is_empty() && drafts[*first].ports.is_some() {
            let text = |end: &'a End| {
                let text = self.aggregate_text(end).unwrap_or_else(|| side(&end.device));
                (!text.is_empty()).then(|| vec![text])
            };
            drafts[*first].ports = Some([text(&link.a), text(&link.b)]);
        }
        for member in others {
            let vlan = drafts[*member].vlan.take();
            drafts[*member].ports = None;
            if drafts[*first].vlan.is_none() {
                drafts[*first].vlan = vlan;
            }
        }
    }

    /// Le débit d'un groupe se compte, si le schéma le demande et si tous ses câbles ont le même. Sinon il manque.
    fn count_speeds(&self, drafts: &mut [Draft], members: &[usize], strands: usize) {
        let Some(first) = members.first().copied() else {
            return;
        };
        let same = members
            .iter()
            .all(|member| drafts[*member].speed == drafts[first].speed);
        if !same || (strands > 1 && !self.document.labels().bundle_speeds) {
            drafts[first].speed = None;
        } else if strands > 1 {
            drafts[first].times = Some(strands);
        }
    }

    /// Les étiquettes de câbles parallèles, sur le premier : ses deux bouts. Leurs VLAN, une fois par réglage.
    fn write_parallels(
        &self,
        drafts: &mut [Draft],
        cables: &[(&'a Link, &[Point])],
        group: usize,
        axis: &[Point],
        members: &[usize],
    ) {
        let (Some(first), [start, second, ..], [.., before, end]) = (members.first().copied(), axis, axis)
        else {
            return;
        };
        let from = &cables[first].0.a.device;
        let goes_with = |cable: usize| cables[cable].0.a.device == *from;
        let end_of = |cable: usize, side: usize| {
            let link = cables[cable].0;
            if goes_with(cable) == (side == 0) {
                &link.a
            } else {
                &link.b
            }
        };
        if drafts[first].ports.is_some() {
            self.count_speeds(drafts, members, members.len());
        }
        // Un « ? » garde le rang d'un port parmi d'autres, ou porte le débit. Sinon il n'apprend rien.
        let has_speed = drafts[first].ports.is_some() && drafts[first].speed.is_some();
        let says =
            [0, 1].map(|side| has_speed || members.iter().any(|cable| self.is_named(end_of(*cable, side))));
        let name = |cable: usize, side: usize| {
            let name = self.name(end_of(cable, side)).filter(|_| says[side]);
            name.unwrap_or_default()
        };
        // De haut en bas, ou de gauche à droite là où les câbles sont plutôt verticaux.
        let is_upright = |a: &Point, b: &Point| (b.y - a.y).abs() > (b.x - a.x).abs();
        let sorted = |place: &dyn Fn(usize) -> Point, upright: bool| {
            let mut placed: Vec<(f64, usize)> = members
                .iter()
                .map(|cable| {
                    let place = place(*cable);
                    (if upright { place.x } else { place.y }, *cable)
                })
                .collect();
            placed.sort_by(|a, b| compare(a.0, b.0));
            placed.into_iter().map(|(_, cable)| cable).collect::<Vec<usize>>()
        };
        for member in members {
            drafts[*member].group = Some(group);
            drafts[*member].whole = true;
        }

        if drafts[first].ports.is_some() {
            let tip = |side: usize| {
                move |cable: usize| {
                    let trace = cables[cable].1;
                    let tip = if goes_with(cable) == (side == 0) {
                        trace.first()
                    } else {
                        trace.last()
                    };
                    tip.copied().unwrap_or_default()
                }
            };
            let orders = [
                sorted(&tip(0), is_upright(start, second)),
                sorted(&tip(1), is_upright(before, end)),
            ];
            let names = [0, 1].map(|side| {
                let names = orders[side].iter().map(|cable| name(*cable, side));
                names.filter(|name| !name.is_empty()).collect::<Vec<&str>>()
            });
            let ways = [way(&names[0]), way(&names[1])];
            let text = |side: usize| {
                let port = &end_of(first, side).interface;
                if members
                    .iter()
                    .all(|cable| end_of(*cable, side).interface == *port)
                {
                    // Une seule interface pour tous : son étiquette, si aucun câble d'avant ne l'a déjà.
                    let is_useful = says[side] || self.aggregate(end_of(first, side)).is_some();
                    return members.iter().filter(|_| is_useful).find_map(|cable| {
                        let own = if goes_with(*cable) { side } else { 1 - side };
                        drafts[*cable].ports.as_ref()?[own].clone()
                    });
                }
                // Deux suites en sens inverse se croisent : en écrire deux plages le cacherait.
                let is_range = match ways[side] {
                    Some(Way::Up) => true,
                    Some(Way::Down) => ways[1 - side] != Some(Way::Up),
                    None => false,
                };
                let names = &names[side];
                if is_range {
                    Some(vec![ranges(names.iter().copied())])
                } else {
                    (!names.is_empty()).then(|| names.iter().map(|name| (*name).to_owned()).collect())
                }
            };
            let ports = [text(0), text(1)];
            drafts[first].ports = Some(ports);
            drafts[first].cables[0] = members.to_vec();
            for member in &members[1..] {
                drafts[*member].ports = None;
            }
        }

        // Les réglages de VLAN, dans l'ordre où l'on voit leurs câbles au milieu. Chacun est porté par son premier câble
        // dans l'ordre du document.
        let middle = |trace: &[Point]| along(trace, length(trace) / 2.0);
        let upright = middle(axis).is_some_and(|(_, side)| side.x.abs() > side.y.abs());
        let in_middle = |cable: usize| middle(cables[cable].1).map_or(Point::default(), |(point, _)| point);
        let mut ranks: HashMap<Option<VlanText>, usize> = HashMap::new();
        let mut settings: Vec<(Option<VlanText>, Vec<usize>)> = Vec::new();
        for cable in sorted(&in_middle, upright) {
            let text = self.own_vlan(cables[cable].0);
            let rank = *ranks.entry(text.clone()).or_insert_with(|| {
                settings.push((text, Vec::new()));
                settings.len() - 1
            });
            settings[rank].1.push(cable);
        }
        for member in members {
            drafts[*member].vlan = None;
        }
        let is_direct = if is_upright(start, end) {
            start.y <= end.y
        } else {
            start.x <= end.x
        };
        let sides = if is_direct { [0, 1] } else { [1, 0] };
        let is_stack = settings.iter().filter(|(text, _)| text.is_some()).count() > 1;
        // Quand on suit un VLAN, les câbles où il ne passe pas pâlissent : inutile de nommer les autres.
        let several = settings.len() > 1 && (is_stack || self.signs.is_none());
        let written = settings
            .into_iter()
            .filter_map(|(text, cables)| Some((text?, cables)));
        for (rank, (text, cables)) in written.enumerate() {
            let prefix =
                several.then(|| prefix(cables.iter().map(|cable| sides.map(|side| name(*cable, side)))));
            let Some(carrier) = cables.iter().copied().min() else {
                continue;
            };
            drafts[carrier].vlan = Some((text, prefix.filter(|prefix| !prefix.is_empty())));
            drafts[carrier].stacked = is_stack.then_some(rank);
            drafts[carrier].cables[1] = cables;
        }
    }
}

fn shown_name(port: &Interface) -> &str {
    if port.name.is_empty() { UNNAMED } else { &port.name }
}

/// Les interfaces de quelques câbles : en plages si les deux bouts ont le même nom, sinon `1/1 — 2/4, 1/3 — 2/1`.
fn prefix<'a>(ends: impl Iterator<Item = [&'a str; 2]> + Clone) -> String {
    if ends.clone().all(|[a, b]| a == b) {
        return ranges(ends.map(|[a, _]| a).filter(|name| !name.is_empty()));
    }
    let pairs = ends.map(|[a, b]| match (a, b) {
        (a, b) if a == b || b.is_empty() => a.to_owned(),
        ("", b) => b.to_owned(),
        (a, b) => format!("{a} {BOTH_ENDS} {b}"),
    });
    pairs.collect::<Vec<String>>().join(", ")
}

#[cfg(test)]
mod tests;
