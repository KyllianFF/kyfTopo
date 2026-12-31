//! Ce que les masques laissent en clair : un nom ou une adresse recopiés dans un port, un agrégat, un VLAN ou le titre, une adresse dans un
//! nom d'équipement, un nom dans une adresse.

use super::{Leaks, Options, Place};
use kyf_model::{Document, Interface, VlanLabels, fold, one_line};
use std::collections::HashSet;
use std::net::Ipv6Addr;

/// En dessous, un nom n'est cherché que comme mot entier : « A » est dans presque tous les textes.
const SHORT: usize = 3;

/// Les textes du fichier où quelque chose reste. Un texte n'y compte que si le schéma le montre.
pub fn leaks(document: &Document, options: &Options) -> Leaks {
    if !options.hide_names && !options.hide_addresses {
        return Leaks::default();
    }
    let secrets = Secrets::new(document, options);
    let settings = document.labels();
    let mut leaks = Leaks::default();
    let mut look = |place: Place, text: &str| {
        if secrets.are_in(text) {
            leaks.add(place, text);
        }
    };
    look(Place::Title, document.title());

    // Les ports où mène un câble, et si ce câble les montre.
    let shows_ports = settings.ports && !settings.compact;
    let mut wired = HashSet::new();
    let mut shown = HashSet::new();
    for link in document.links() {
        for end in [&link.a, &link.b] {
            let Some(port) = &end.interface else { continue };
            wired.insert((&end.device, port));
            if link.shows_ports.unwrap_or(shows_ports) {
                shown.insert((&end.device, port));
            }
        }
    }
    // Le texte d'un agrégat dit son nom et tous ses ports, câblés ou non. En compact, son nom seul.
    for group in document.aggregates() {
        let has = |ports: &HashSet<_>| {
            group
                .members
                .iter()
                .any(|port| ports.contains(&(&group.device, port)))
        };
        let is_shown = has(&shown);
        if is_shown || (settings.compact && has(&wired)) {
            look(Place::AggregateName, &group.name);
        }
        if is_shown {
            shown.extend(group.members.iter().map(|port| (&group.device, port)));
        }
    }
    for device in document.devices() {
        if !options.hide_names {
            look(Place::DeviceName, &device.name);
        }
        let address = device
            .shown_address()
            .filter(|_| settings.addresses && !options.hide_addresses);
        if let Some(address) = address {
            look(Place::DeviceAddress, address);
        }
        let is_shown = |port: &&Interface| shown.contains(&(&device.id, &port.id));
        for port in device.interfaces.iter().filter(is_shown) {
            look(Place::PortName, &port.name);
        }
    }
    if options.legend && settings.vlans != VlanLabels::Hidden && !settings.compact {
        for vlan in document.vlans() {
            look(Place::VlanName, &vlan.name);
        }
    }
    leaks
}

/// Ce qui est masqué.
struct Secrets {
    /// Les noms et les adresses masqués, sans majuscules ni accents.
    words: HashSet<Vec<char>>,
    /// Leurs longueurs, de la plus petite à la plus grande.
    lengths: Vec<usize>,
    /// Une adresse compte, même si aucun équipement ne la porte.
    any_address: bool,
}

impl Secrets {
    fn new(document: &Document, options: &Options) -> Self {
        let mut words = HashSet::new();
        let mut hide = |text: &str| {
            let word: Vec<char> = fold(&one_line(text)).chars().collect();
            if !word.is_empty() {
                words.insert(word);
            }
        };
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
        let mut lengths: Vec<usize> = words.iter().map(Vec::len).collect();
        lengths.sort_unstable();
        lengths.dedup();
        Self {
            words,
            lengths,
            any_address: options.hide_addresses,
        }
    }

    /// Vrai si l'un d'eux est dans ce texte. Dans le doute, oui : mieux vaut un avis de trop.
    fn are_in(&self, text: &str) -> bool {
        if self.any_address && has_address(text) {
            return true;
        }
        let text: Vec<char> = fold(&one_line(text)).chars().collect();
        let is_edge = |at: Option<usize>| {
            let near = at.and_then(|at| text.get(at));
            near.is_none_or(|near| !near.is_alphanumeric())
        };
        (0..text.len()).any(|from| {
            let lengths = self
                .lengths
                .iter()
                .take_while(|length| from + **length <= text.len());
            lengths.copied().any(|length| {
                let is_whole = || is_edge(from.checked_sub(1)) && is_edge(Some(from + length));
                text.get(from..from + length)
                    .is_some_and(|part| self.words.contains(part) && (length >= SHORT || is_whole()))
            })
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
