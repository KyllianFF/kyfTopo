//! Ce que les masques laissent en clair : un nom ou une adresse recopiés dans un port, un agrégat, un VLAN ou le titre, une adresse dans un
//! nom d'équipement, un nom dans une adresse.

use super::said::SaidPorts;
use super::{Leaks, Options, Place};
use kyf_layout::{Layout, cable_labels};
use kyf_model::{Document, ObjectId, VlanLabels, fold, one_line};
use std::collections::HashSet;
use std::net::Ipv6Addr;

/// En dessous, un nom n'est cherché que comme mot entier : « A » est dans presque tous les textes.
const SHORT: usize = 3;

/// Les textes libres du fichier, tels que le schéma les a. Un nom ou une adresse que l'on masque n'y est pas.
pub fn texts<'a>(document: &'a Document, layout: &Layout, options: &Options) -> Vec<(Place, &'a str)> {
    let mut all = vec![(Place::Title, document.title())];
    all.extend(Told::default().texts(document, layout, options));
    all
}

/// Ce que d'autres pages du même fichier ont déjà dit : un objet qui est sur deux pages ne se compte qu'une fois.
#[derive(Default)]
pub struct Told<'a> {
    aggregates: HashSet<&'a ObjectId>,
    pub devices: HashSet<&'a ObjectId>,
    ports: HashSet<(&'a ObjectId, &'a ObjectId)>,
    vlans: HashSet<&'a ObjectId>,
    relations: HashSet<&'a ObjectId>,
}

impl<'a> Told<'a> {
    /// Ceux de cette page, sauf le titre du schéma.
    pub fn texts(
        &mut self,
        document: &'a Document,
        layout: &Layout,
        options: &Options,
    ) -> Vec<(Place, &'a str)> {
        let settings = document.labels();
        let mut all = Vec::new();
        let said = SaidPorts::new(document, layout, &cable_labels(document, layout));
        let groups = document.aggregates().iter();
        let groups = groups.filter(|group| said.has_aggregate(group) && self.aggregates.insert(&group.id));
        all.extend(groups.map(|group| (Place::AggregateName, &*group.name)));
        for device in document.devices() {
            let is_new = self.devices.insert(&device.id);
            if is_new && !options.hide_names {
                all.push((Place::DeviceName, &device.name));
            }
            let address = device
                .shown_address()
                .filter(|_| is_new && settings.addresses && !options.hide_addresses);
            all.extend(address.map(|address| (Place::DeviceAddress, address)));
            let ports = device.interfaces.iter();
            let ports = ports.filter(|port| {
                said.has_port(&device.id, &port.id) && self.ports.insert((&device.id, &port.id))
            });
            all.extend(ports.map(|port| (Place::PortName, &*port.name)));
        }
        let named = kyf_layout::relations::named(document);
        let named = named
            .into_iter()
            .filter_map(|rank| document.relations().get(rank));
        let named = named.filter(|own| !own.name.trim().is_empty() && self.relations.insert(&own.id));
        all.extend(named.map(|own| (Place::RelationName, &*own.name)));
        let areas = document.areas().iter().filter(|area| !area.name.is_empty());
        all.extend(areas.map(|area| (Place::AreaName, &*area.name)));
        let notes = document.notes().iter();
        let notes = notes.filter(|note| kyf_layout::note_frame(note).is_some() && !note.text.is_empty());
        all.extend(notes.map(|note| (Place::NoteText, &*note.text)));
        if options.legend && settings.vlans != VlanLabels::Hidden && !settings.compact {
            let vlans = document.vlans().iter().filter(|vlan| self.vlans.insert(&vlan.id));
            all.extend(vlans.map(|vlan| (Place::VlanName, &*vlan.name)));
        }
        all
    }
}

/// Les textes du fichier où quelque chose reste.
pub fn leaks(document: &Document, layout: &Layout, options: &Options) -> Leaks {
    let mut leaks = Leaks::default();
    if !options.hide_names && !options.hide_addresses {
        return leaks;
    }
    let secrets = Secrets::new(document, options);
    for (place, text) in texts(document, layout, options) {
        if secrets.are_in(text) {
            leaks.add(place, text);
        }
    }
    leaks
}

/// Ce qui est masqué, sans majuscules ni accents.
struct Secrets {
    /// Rangés, et aucun n'est le début d'un autre : celui par lequel commence un texte, s'il y en a un, est donc le dernier qui n'est pas
    /// après ce texte.
    words: Vec<String>,
    /// Ceux de moins de [`SHORT`] signes.
    short: Vec<String>,
    /// Une adresse compte, même si aucun équipement ne la porte.
    any_address: bool,
}

impl Secrets {
    fn new(document: &Document, options: &Options) -> Self {
        let mut words = Vec::new();
        let mut hide = |text: &str| words.push(fold(&one_line(text)));
        for device in document.devices() {
            if options.hide_names {
                hide(&device.name);
            }
            if options.hide_addresses {
                let ports = device.interfaces.iter().map(|port| &port.address);
                for address in ports.chain([&device.address]).flatten() {
                    hide(address);
                    // Sans son masque de réseau.
                    hide(address.split('/').next().unwrap_or_default());
                }
            }
        }
        words.retain(|word| !word.is_empty());
        words.sort_unstable();
        let is_short = |word: &String| word.chars().nth(SHORT - 1).is_none();
        let (mut short, mut words): (Vec<String>, Vec<String>) = words.into_iter().partition(is_short);
        short.dedup();
        // Qui contient « sw-10 » contient « sw-1 » : le plus court suffit.
        words.dedup_by(|next, kept| next.starts_with(kept.as_str()));
        Self {
            words,
            short,
            any_address: options.hide_addresses,
        }
    }

    /// Vrai si l'un d'eux est dans ce texte. Dans le doute, oui : mieux vaut un avis de trop.
    fn are_in(&self, text: &str) -> bool {
        if self.any_address && has_address(text) {
            return true;
        }
        let text = fold(&one_line(text));
        let mut before = None;
        text.char_indices().any(|(at, one)| {
            let rest = &text[at..];
            let is_start = !before.replace(one).is_some_and(char::is_alphanumeric);
            let next = self.words.partition_point(|word| word.as_str() <= rest);
            let last = next.checked_sub(1).and_then(|last| self.words.get(last));
            last.is_some_and(|word| rest.starts_with(word.as_str())) || (is_start && self.has_short(rest))
        })
    }

    /// Vrai si ce texte commence par un mot court, entier.
    fn has_short(&self, text: &str) -> bool {
        let ends = text.char_indices().map(|(at, one)| at + one.len_utf8());
        ends.take(SHORT - 1).any(|end| {
            let (word, rest) = text.split_at(end);
            let is_whole = !rest.starts_with(char::is_alphanumeric);
            is_whole && self.short.binary_search_by(|own| own.as_str().cmp(word)).is_ok()
        })
    }
}

/// Vrai si ce texte contient une adresse IPv4 ou IPv6.
fn has_address(text: &str) -> bool {
    let has_v4 = text
        .split(|one: char| !one.is_ascii_digit() && one != '.')
        .any(|word| {
            let parts: Vec<bool> = word.split('.').map(|part| part.parse::<u8>().is_ok()).collect();
            parts.windows(4).any(|four| four.iter().all(|is_byte| *is_byte))
        });
    has_v4
        || text
            .split(|one: char| !one.is_ascii_hexdigit() && one != ':')
            .any(|word| word.len() > 2 && word.parse::<Ipv6Addr>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyf_model::{Device, ObjectId, Position};

    /// La recherche en un passage trouve la même chose qu'en essayant chaque nom à chaque place.
    #[test]
    fn un_nom_masque_se_trouve_ou_qu_il_soit() {
        let signs: Vec<char> = "aabé-. ".chars().collect();
        let mut seed = 5_u64;
        let mut text = |most: u64| -> String {
            let mut below = |count: u64| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (seed >> 33) % count
            };
            (0..below(most))
                .map(|_| signs[below(signs.len() as u64) as usize])
                .collect()
        };
        let options = Options {
            hide_names: true,
            ..Options::default()
        };
        let mut found = 0;
        for _ in 0..4_000 {
            let names: Vec<String> = (0..4).map(|_| text(7)).collect();
            let devices = names.iter().enumerate().map(|(rank, name)| {
                Device::new(
                    ObjectId::new(format!("d{rank}")),
                    "switch",
                    name.as_str(),
                    Position::default(),
                )
            });
            let document = Document::new("", devices.collect(), Vec::new()).unwrap();
            let text = text(16);
            let plain = fold(&one_line(&text));
            let expected = names.iter().map(|name| fold(&one_line(name))).any(|name| {
                let is_part = |one: Option<char>| one.is_some_and(char::is_alphanumeric);
                !name.is_empty()
                    && plain.char_indices().any(|(at, _)| {
                        let (before, rest) = plain.split_at(at);
                        rest.strip_prefix(name.as_str()).is_some_and(|after| {
                            let is_whole = !is_part(before.chars().last()) && !is_part(after.chars().next());
                            name.chars().count() >= SHORT || is_whole
                        })
                    })
            });
            let is_found = Secrets::new(&document, &options).are_in(&text);
            assert_eq!(is_found, expected, "{names:?} dans « {text} »");
            found += usize::from(is_found);
        }
        assert!((400..3_600).contains(&found), "{found}");
    }

    #[test]
    fn une_adresse_se_reconnait_dans_un_texte() {
        for text in [
            "10.0.0.1",
            "vers 10.0.0.1/24",
            "IP10.0.0.1.",
            "fe80::1%eth0",
            "(2001:db8::)",
            "::1",
        ] {
            assert!(has_address(text), "{text}");
        }
        for text in [
            "",
            "Gi1/0/1",
            "v1.2.3",
            "300.1.1.1",
            "10.0.0",
            "::",
            "12:30",
            "Po1",
            "a.b.c.d",
        ] {
            assert!(!has_address(text), "{text}");
        }
    }
}
