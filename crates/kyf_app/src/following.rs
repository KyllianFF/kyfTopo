//! Suivre un VLAN sur le plan (planche 2P) : quels VLAN le schéma a, et par où passe celui que l'on suit.
//!
//! Regarder n'est pas modifier : rien ici ne change le document, son fichier ni l'historique.
//!
//! Un câble porte un VLAN si l'un de ses bouts le note, tagué ou non, seul, dans une plage ou par son agrégat. Une liste qui dit « tous »
//! le porte aussi, mais n'en nomme aucun. Un bout sans rien de noté, ou un trunk sans liste, ne dit rien : ni oui, ni non.
//!
//! Si l'autre bout ne le prend pas :
//! - la Revue le dit : le câble ressort, avec une alerte. C'est sa règle, [`Faults`], et il n'y en a pas d'autre ;
//! - elle se tait : le VLAN n'y passe pas, et le câble pâlit. Sauf devant un poste ou une borne, qui reçoit souvent plus de VLAN qu'il
//!   n'en emploie.
//!
//! Il ne passe pas non plus par un port coupé : le câble ressort, et se compte à part. Un agrégat dont il reste un câble, lui, le laisse
//! passer.

use crate::focus::{Target, Ties};
use crate::legend::{Ends, declared, tagged};
use crate::review::{Faults, VlanSet, Way, has_say, is_apart, is_plain, name, relays, voice};
use crate::texts::count;
use kyf_layout::{Sign, Signs, tint};
use kyf_model::{
    Device, Document, End, Link, ObjectId, PortMode, PortVlans, Vlan, VlanId, one_line, shorten,
};
use kyf_scene::Token;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod aggregate;
pub mod texts;

/// Lettres du nom d'un équipement dans une étiquette, au plus.
const MAX_NAME: usize = 24;

/// Un VLAN du schéma : déclaré, ou nommé par un câble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// Son numéro.
    pub number: VlanId,
    /// Son nom, sur une ligne. `None` : il n'est pas déclaré, ou n'a pas de nom.
    pub name: Option<String>,
    /// Sa couleur, s'il en a une.
    pub tint: Option<Token>,
    /// Combien de câbles le portent, sans ceux dont un port est coupé.
    pub cables: usize,
    /// Combien le porteraient si l'un de leurs ports n'était pas coupé.
    pub shut: usize,
}

impl Known {
    /// Un VLAN que le schéma déclare, sans regarder ses câbles.
    pub(crate) fn declared(vlan: &Vlan) -> Self {
        Self {
            number: vlan.number,
            name: told(&vlan.name),
            tint: vlan.color.map(tint),
            cables: 0,
            shut: 0,
        }
    }

    /// Vrai si un câble le montre : sinon, rien à suivre.
    pub fn is_shown(&self) -> bool {
        self.cables + self.shut > 0
    }
}

/// Les VLAN du schéma, par numéro : ceux qu'il déclare, et ceux qu'un de ses câbles nomme. `sheet` : la page que l'on voit, telle que la
/// rend [`Document::on_page`] ; on n'y compte que ses câbles, ceux de ses renvois compris. C'est le document lui-même s'il n'a qu'une page.
pub fn known(document: &Document, sheet: &Document) -> Vec<Known> {
    let reader = Reader::new(sheet);
    let beyond = sheet.beyond().map(|beyond| Reader::new(&beyond.document));
    // Beaucoup de câbles disent la même chose : chaque réglage ne se lit qu'une fois.
    let mut settings: HashMap<Case<'_>, usize> = HashMap::new();
    for reader in [Some(&reader), beyond.as_ref()].into_iter().flatten() {
        for link in reader.sheet.links() {
            *settings.entry(reader.case(link)).or_default() += 1;
        }
    }
    let size = usize::from(VlanId::MAX) + 1;
    let (mut cables, mut shut) = (vec![0_usize; size], vec![0_usize; size]);
    for (case, number) in settings {
        let counts = if case.is_shut { &mut shut } else { &mut cables };
        for vlan in case.road().carried.numbers() {
            counts[usize::from(vlan)] += number;
        }
    }
    let (named, declared) = (named(document, &reader), declared(sheet));
    let all = (1..=VlanId::MAX).filter_map(VlanId::new);
    all.filter_map(|number| {
        let (at, own) = (usize::from(number.number()), declared.get(&number));
        (own.is_some() || named.has(number)).then(|| Known {
            number,
            name: own.and_then(|vlan| told(&vlan.name)),
            tint: own.and_then(|vlan| vlan.color).map(tint),
            cables: cables[at],
            shut: shut[at],
        })
    })
    .collect()
}

/// Le nom d'un VLAN, s'il en a un.
fn told(name: &str) -> Option<String> {
    Some(one_line(name).trim().to_owned()).filter(|name| !name.is_empty())
}

/// Les VLAN que nomment les câbles de ce document, sur toutes ses pages. « Tous » n'en nomme aucun.
fn named(document: &Document, reader: &Reader<'_>) -> VlanSet {
    // Une seule page : ses câbles sont déjà lus.
    let own = (!std::ptr::eq(document, reader.sheet)).then(|| Ends::new(document));
    let ends = own.as_ref().unwrap_or(&reader.ends);
    let links = document.links().iter().flat_map(|link| [&link.a, &link.b]);
    let all: HashSet<&PortVlans> = links.filter_map(|end| ends.of(end)).collect();
    let mut named = VlanSet::default();
    for vlans in all {
        let noted = Noted::new(vlans);
        if let Some(list) = noted.list.filter(|_| !noted.is_all) {
            named.add(&list);
        }
        for vlan in [noted.untagged, noted.voice].into_iter().flatten() {
            named.put(vlan);
        }
    }
    named
}

/// Le VLAN suivant ou précédent qu'un câble porte, après celui-ci. Après le dernier vient le premier. `None` s'il n'y en a pas d'autre.
pub fn beside(known: &[Known], from: VlanId, is_back: bool) -> Option<VlanId> {
    let mut all: Vec<VlanId> = known
        .iter()
        .filter(|one| one.is_shown() && one.number != from)
        .map(|one| one.number)
        .collect();
    if is_back {
        all.reverse();
    }
    let is_after = |one: &&VlanId| if is_back { **one < from } else { **one > from };
    all.iter().find(is_after).or(all.first()).copied()
}

/// Par où passe un VLAN. Ses rangs sont ceux de la page que l'on voit. Un câble qui la quitte y compte : son renvoi le montre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passing {
    /// Le VLAN.
    pub vlan: Known,
    /// Combien d'équipements sont au bout de ses câbles. Un câble dont un port est coupé n'en atteint aucun.
    pub devices: usize,
    /// Combien de ses câbles ne le portent que d'un côté.
    pub one_sided: usize,
    /// Combien le portent tagué d'un côté et non tagué de l'autre, alors qu'un autre VLAN s'y mêle.
    pub mixed: usize,
    /// Ce que dit chacun de ses câbles.
    signs: Arc<Signs>,
    /// Pour chaque câble, s'il le porte, port coupé ou non.
    cables: Vec<bool>,
    /// Pour chaque équipement, s'il est au bout de l'un d'eux.
    reached: Vec<bool>,
    /// Pour chaque renvoi, si l'un de ses câbles le porte.
    exits: Vec<bool>,
}

impl Passing {
    /// Par où passe ce VLAN sur la page que l'on voit : voir [`known`]. `None` si le document ne le déclare pas et qu'aucun de ses câbles
    /// ne le nomme, sur aucune page.
    pub fn of(document: &Document, sheet: &Document, number: VlanId) -> Option<Self> {
        // Une page a tous les VLAN déclarés. C'est elle qui dit leur nom : d'un export, elle seule est masquée.
        let declared = declared(sheet).remove(&number);
        let reader = Reader::new(sheet);
        if declared.is_none() && !named(document, &reader).has(number) {
            return None;
        }
        let color = declared.and_then(|vlan| vlan.color).map(tint);
        let mut own = Cables::read(&reader, number, color);
        let mut exits = Vec::new();
        if let Some(beyond) = sheet.beyond() {
            let leaving = Cables::read(&Reader::new(&beyond.document), number, color);
            let carries = |rank: &usize| leaving.carried.get(*rank).copied().unwrap_or(false);
            exits = beyond
                .leads
                .iter()
                .map(|lead| lead.links.iter().any(carries))
                .collect();
            own.reached.extend(leaving.reached);
            own.signs.extend(leaving.signs);
            own.one_sided += leaving.one_sided;
            own.mixed += leaving.mixed;
            own.shut += leaving.shut;
        }
        let devices = sheet.devices().iter();
        let reached: Vec<bool> = devices.map(|device| own.reached.contains(&device.id)).collect();
        Some(Self {
            vlan: Known {
                number,
                name: declared.and_then(|vlan| told(&vlan.name)),
                tint: color,
                cables: own.signs.len() - own.shut,
                shut: own.shut,
            },
            devices: reached.iter().filter(|is| **is).count(),
            one_sided: own.one_sided,
            mixed: own.mixed,
            signs: Arc::new(own.signs),
            cables: own.carried,
            reached,
            exits,
        })
    }

    /// Ce que dit chacun de ses câbles, pour écrire le plan.
    pub(crate) fn signs(&self) -> &Arc<Signs> {
        &self.signs
    }

    /// S'il y est tagué, puis non tagué : les lettres que ses étiquettes écrivent.
    pub(crate) fn letters(&self) -> [bool; 2] {
        let starts = |letter: char| self.signs.values().any(|sign| sign.text.starts_with(letter));
        // « T 30 / U 30 » a les deux.
        [starts('T'), self.mixed > 0 || starts('U')]
    }

    /// « 4 câbles, 5 équipements, 1 d'un seul côté » : tout, là où la place ne manque pas.
    pub fn detail(&self) -> String {
        let whole = self.summary(false);
        if self.vlan.cables == 0 {
            return whole;
        }
        let devices = format!("{} équipement{}", count(self.devices), plural(self.devices));
        match whole.split_once(", ") {
            // Le reste suit les équipements ; seuls, ils y sont déjà.
            Some((cables, rest)) if rest != devices => format!("{cables}, {devices}, {rest}"),
            _ => whole,
        }
    }

    /// « 4 câbles, 5 équipements ». `short` : là où la place manque, les câbles seulement. Ceux où il s'arrête se disent toujours, et ceux
    /// dont un port est coupé se comptent à part.
    pub fn summary(&self, short: bool) -> String {
        let (cables, shut) = (cables(self.vlan.cables), self.vlan.shut);
        if self.vlan.cables == 0 {
            return match shut {
                0 => "Rien sur cette page".to_owned(),
                _ => format!("{} à port coupé", self::cables(shut)),
            };
        }
        let mut parts = vec![cables];
        match (self.one_sided, self.mixed) {
            (0, 0) => {}
            (one_sided, 0) => parts.push(format!("{} d'un seul côté", count(one_sided))),
            // Ses deux bouts le portent, mais pas de la même façon.
            (one_sided, mixed) => parts.push(format!("{} en désaccord", count(one_sided + mixed))),
        }
        if shut > 0 {
            let what = if short { "coupé" } else { "à port coupé" };
            let end = if short { plural(shut) } else { "" };
            parts.push(format!("{} {what}{end}", count(shut)));
        }
        if parts.len() == 1 && !short {
            parts.push(format!(
                "{} équipement{}",
                count(self.devices),
                plural(self.devices)
            ));
        }
        parts.join(", ")
    }
}

/// Les câbles d'un document qui portent un VLAN : ceux d'une page, ou ceux qui la quittent.
struct Cables {
    signs: Signs,
    /// Pour chaque câble, s'il le porte.
    carried: Vec<bool>,
    /// Les équipements au bout de l'un d'eux.
    reached: HashSet<ObjectId>,
    one_sided: usize,
    mixed: usize,
    shut: usize,
}

impl Cables {
    fn read(reader: &Reader<'_>, number: VlanId, color: Option<Token>) -> Self {
        let sheet = reader.sheet;
        let mut known: HashMap<Case<'_>, Option<Says>> = HashMap::new();
        let mut carried = vec![false; sheet.links().len()];
        let mut reached = HashSet::new();
        let (mut signs, mut one_sided, mut mixed) = (Signs::new(), 0, 0);
        let mut shut = vec![false; sheet.links().len()];
        let plain: [Arc<Sign>; 2] = ["T", "U"].map(|letter| Arc::new(sign(letter, number, color)));
        let halts = |plain: &Sign, text: String| {
            Arc::new(Sign {
                text,
                alert: true,
                ..plain.clone()
            })
        };
        let severed = plain
            .each_ref()
            .map(|plain| halts(plain, format!("{}, port coupé", plain.text)));
        let both = halts(&plain[0], format!("T {number} / U {number}"));
        for (rank, link) in sheet.links().iter().enumerate() {
            let case = reader.case(link);
            let says = known.entry(case).or_insert_with(|| case.road().says(number));
            let Some(says) = *says else { continue };
            carried[rank] = true;
            let letter = usize::from(!says.is_tagged);
            if !case.is_shut {
                reached.extend([&link.a, &link.b].map(|end| end.device.clone()));
            }
            let own = match says.ends {
                _ if case.is_shut => {
                    shut[rank] = true;
                    Arc::clone(&severed[letter])
                }
                _ if !says.is_fault => Arc::clone(&plain[letter]),
                [true, true] => {
                    mixed += 1;
                    Arc::clone(&both)
                }
                [is_first, _] => {
                    one_sided += 1;
                    let side = if is_first { &link.a } else { &link.b };
                    let device = sheet.device(&side.device).map(name).unwrap_or_default();
                    Arc::new(lonely(&plain[letter], &device))
                }
            };
            signs.insert(link.id.clone(), own);
        }
        aggregate::gather(sheet, &mut signs, &shut);
        Self {
            signs,
            carried,
            reached,
            one_sided,
            mixed,
            shut: shut.into_iter().filter(|is| *is).count(),
        }
    }
}

/// « 4 câbles ».
pub fn cables(number: usize) -> String {
    format!("{} câble{}", count(number), plural(number))
}

fn plural(number: usize) -> &'static str {
    if number < 2 { "" } else { "s" }
}

/// Par où passe le VLAN suivi, dans un plan : un agrégat n'y est qu'un trait.
pub(crate) struct Shown {
    passing: Arc<Passing>,
    /// Pour le premier câble de chaque agrégat, si l'un d'eux le porte.
    bundles: Vec<bool>,
}

impl Shown {
    pub(crate) fn new(passing: Arc<Passing>, ties: &Ties) -> Self {
        let mut bundles = vec![false; passing.cables.len()];
        for (rank, _) in passing.cables.iter().enumerate().filter(|(_, is)| **is) {
            if let Some(bundle) = ties.bundle(rank).and_then(|bundle| bundles.get_mut(bundle)) {
                *bundle = true;
            }
        }
        Self { passing, bundles }
    }

    pub(crate) fn passing(&self) -> &Arc<Passing> {
        &self.passing
    }

    /// Vrai si le VLAN passe par là.
    pub(crate) fn has(&self, target: Target, ties: &Ties) -> bool {
        let is = |all: &[bool], rank: usize| all.get(rank).copied().unwrap_or(false);
        match target {
            Target::Device(rank) => is(&self.passing.reached, rank),
            Target::Cable(rank) => is(&self.bundles, rank),
            Target::Cables(set) => ties.set(set).iter().any(|rank| is(&self.passing.cables, *rank)),
            Target::Exit(rank) => is(&self.passing.exits, rank),
            // Elles ne se montrent pas tant que l'on en suit un.
            Target::Relation(_) => true,
            // Une zone n'a pas de VLAN : elle reste telle quelle.
            Target::Area(_) | Target::Note(_) => true,
        }
    }
}

/// Ce que note un bout de câble.
struct Noted {
    untagged: Option<VlanId>,
    /// Ses VLAN tagués. `None` en accès, ou dans un trunk sans liste.
    list: Option<VlanSet>,
    /// Sa liste dit « tous ».
    is_all: bool,
    /// Celui de la voix, tagué aussi : voir [`voice`].
    voice: Option<VlanId>,
    /// Il ne refuse rien : il en prend tous, ou ne dit pas lesquels. Un port d'accès qui a son VLAN n'en prend pas d'autre.
    is_open: bool,
}

impl Noted {
    fn new(vlans: &PortVlans) -> Self {
        let list = tagged(vlans).map(VlanSet::new);
        let is_all = list.as_ref().is_some_and(VlanSet::is_all);
        let says_nothing = match vlans.mode {
            PortMode::Access => vlans.untagged.is_none(),
            PortMode::Trunk | PortMode::Hybrid => list.is_none(),
        };
        Self {
            untagged: vlans.untagged,
            list,
            is_all,
            voice: voice(vlans),
            is_open: is_all || says_nothing,
        }
    }

    /// Ceux qu'il porte tagués.
    fn tagged(&self) -> VlanSet {
        let mut tagged = self.list.clone().unwrap_or_default();
        tagged.remove(self.untagged);
        if let Some(vlan) = self.voice {
            tagged.put(vlan);
        }
        tagged
    }

    fn carried(&self) -> VlanSet {
        let mut carried = self.tagged();
        if let Some(vlan) = self.untagged {
            carried.put(vlan);
        }
        carried
    }

    /// Parmi ceux que l'on lui envoie, ceux qu'il ne prend pas. Une liste « tous » sans ceux qu'un switch se réserve ne refuse rien.
    fn refused(&self, sent: &VlanSet) -> VlanSet {
        if self.is_open {
            return VlanSet::default();
        }
        sent.without(&self.carried())
    }
}

/// Tout ce qui décide des VLAN d'un câble. Beaucoup de câbles ont le même.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Case<'a> {
    ends: [Option<&'a PortVlans>; 2],
    /// Pour chaque bout, s'il est fait pour passer tout ce qu'il reçoit.
    relays: [bool; 2],
    /// Vrai si la Revue compare les deux bouts.
    is_compared: bool,
    /// Vrai si un port est coupé, à un bout ou aux deux.
    is_shut: bool,
}

impl Case<'_> {
    fn road(self) -> Road {
        let ends = self.ends.map(|vlans| vlans.map(Noted::new));
        let mut carried = VlanSet::default();
        for end in ends.iter().flatten() {
            carried.add(&end.carried());
        }
        let mut faults = VlanSet::default();
        if let ([Some(a), Some(b)], true) = (self.ends, self.is_compared) {
            let way = |vlans, relays| Way { vlans, relays };
            faults = Faults::between(way(a, self.relays[0]), way(b, self.relays[1])).vlans();
        }
        if let [Some(a), Some(b)] = &ends {
            for (from, to, relays) in [(a, b, self.relays[1]), (b, a, self.relays[0])] {
                // Seuls ceux qu'il envoie tagués : un VLAN non tagué ne s'arrête que devant un autre, et la Revue le dit.
                if from.is_all || self.is_compared && relays {
                    carried = carried.without(&to.refused(&from.tagged()).without(&faults));
                }
            }
        }
        Road {
            ends,
            carried,
            faults,
        }
    }
}

/// Ce qui passe par un câble.
struct Road {
    ends: [Option<Noted>; 2],
    /// Les VLAN qu'il porte, même s'ils s'arrêtent à un bout.
    carried: VlanSet,
    /// Ceux où la Revue trouve à redire.
    faults: VlanSet,
}

/// Ce qu'un câble dit d'un VLAN qu'il porte.
#[derive(Clone, Copy)]
struct Says {
    /// Pour chaque bout, s'il le porte.
    ends: [bool; 2],
    /// Tagué à un bout au moins. Face à un bout non tagué, comme un téléphone, il passe tagué sur le câble.
    is_tagged: bool,
    is_fault: bool,
}

impl Road {
    fn says(&self, vlan: VlanId) -> Option<Says> {
        let of = |test: fn(&Noted) -> VlanSet| {
            let ends = self.ends.each_ref();
            ends.map(|end| end.as_ref().is_some_and(|end| test(end).has(vlan)))
        };
        self.carried.has(vlan).then(|| Says {
            ends: of(Noted::carried),
            is_tagged: of(Noted::tagged).contains(&true),
            is_fault: self.faults.has(vlan),
        })
    }
}

/// Ce qui n'est pas ordinaire à un port.
#[derive(Clone, Copy, Default)]
struct Odd {
    is_shut: bool,
    is_apart: bool,
}

/// De quoi lire les câbles d'une page.
struct Reader<'a> {
    sheet: &'a Document,
    ends: Ends<'a>,
    /// Les ports coupés, ou que la Revue ne compare pas. Les autres sont ordinaires.
    odd: HashMap<(&'a ObjectId, &'a ObjectId), Odd>,
}

impl<'a> Reader<'a> {
    fn new(sheet: &'a Document) -> Self {
        let mut odd = HashMap::new();
        for device in sheet.devices() {
            for port in &device.interfaces {
                let own = Odd {
                    is_shut: port.disabled,
                    is_apart: is_apart(port),
                };
                if own.is_shut || own.is_apart {
                    odd.insert((&device.id, &port.id), own);
                }
            }
        }
        Self {
            sheet,
            ends: Ends::new(sheet),
            odd,
        }
    }

    fn case(&self, link: &'a Link) -> Case<'a> {
        let both = [&link.a, &link.b];
        let odd = both.map(|end: &End| {
            let port = end.interface.as_ref();
            let own = port.and_then(|port| self.odd.get(&(&end.device, port)));
            own.copied().unwrap_or_default()
        });
        let devices = both.map(|end| self.sheet.device(&end.device));
        let is = |test: fn(&Device) -> bool| devices.map(|device| device.is_some_and(test));
        Case {
            ends: both.map(|end| self.ends.of(end)),
            relays: is(relays),
            is_compared: is_plain(link.medium)
                && is(has_say) == [true, true]
                && !odd.iter().any(|own| own.is_apart),
            is_shut: odd.iter().any(|own| own.is_shut),
        }
    }
}

/// « T 30 ».
fn sign(letter: &str, vlan: VlanId, color: Option<Token>) -> Sign {
    let text = format!("{letter} {vlan}");
    Sign {
        short: text.clone(),
        text,
        full: None,
        color,
        alert: false,
    }
}

/// « T 30, côté SW-Core seulement ».
fn lonely(plain: &Sign, device: &str) -> Sign {
    let write = |device: &str| format!("{}, côté {device} seulement", plain.text);
    let (mut short, is_cut) = shorten(device, MAX_NAME);
    if is_cut {
        short.push('…');
    }
    Sign {
        text: write(&short),
        full: is_cut.then(|| write(device)),
        alert: true,
        ..plain.clone()
    }
}

#[cfg(test)]
mod tests;
