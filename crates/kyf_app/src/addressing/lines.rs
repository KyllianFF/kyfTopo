//! Les lignes du détail : une plage ouverte avec ses trous, ce qui est hors de sa plage, et ce que trouve la recherche.
//!
//! Une ligne n'est que des rangs : ses textes se font quand elle se voit. Une plage peut en avoir des milliers.

use super::{Addressing, Content, Holder, Mentioned, Source, key, texts};
use kyf_model::ObjectId;
use std::net::IpAddr;

/// Une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// Une adresse prise : sa plage, son rang, et celui de qui l'a. `None` : une passerelle que personne ne porte.
    Taken {
        /// Le rang de la plage.
        range: usize,
        /// Le rang de l'adresse dans la plage.
        taken: usize,
        /// Le rang de celui qui l'a, parmi ceux de cette adresse.
        holder: Option<usize>,
    },
    /// Le doublon de cette adresse.
    Double {
        /// Le rang de la plage.
        range: usize,
        /// Le rang de l'adresse dans la plage.
        taken: usize,
        /// Le rang du doublon, parmi ceux de cette adresse.
        clash: usize,
    },
    /// Des adresses libres qui se suivent : la plage, et le rang du trou.
    Gap {
        /// Le rang de la plage.
        range: usize,
        /// Le rang du trou.
        gap: usize,
    },
    /// Des adresses écrites quelque part sans être à personne : la plage, et leur rang.
    Doubt {
        /// Le rang de la plage.
        range: usize,
        /// Leur rang parmi celles de la plage.
        doubt: usize,
    },
    /// Une plage plus petite, à sa place dans celle qui la contient.
    Nested {
        /// Le rang de la plage.
        range: usize,
        /// Son rang parmi celles qu'elle contient.
        nested: usize,
    },
    /// Une adresse hors de sa plage.
    Stray(usize),
    /// Pourquoi elle l'est.
    Why(usize),
    /// « Pas comptées », et combien.
    Uncounted,
    /// L'une d'elles.
    Left(usize),
    /// Son doublon.
    LeftDouble(usize, usize),
    /// Combien d'adresses la recherche a trouvées.
    Count(usize),
    /// Celle que l'on cherche, et que personne n'a.
    Asked(IpAddr),
}

impl Line {
    /// Vrai si l'on peut s'y arrêter : une adresse, ou un trou.
    pub const fn is_stop(self) -> bool {
        matches!(
            self,
            Self::Taken { .. }
                | Self::Gap { .. }
                | Self::Doubt { .. }
                | Self::Stray(_)
                | Self::Left(_)
                | Self::Asked(_)
        )
    }

    /// Vrai si elle dit ce qui ne va pas dans la ligne d'avant.
    pub const fn is_warning(self) -> bool {
        matches!(self, Self::Double { .. } | Self::Why(_) | Self::LeftDouble(..))
    }
}

/// Ce que l'on ouvre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    /// Une plage.
    Range(usize),
    /// Ce qui est hors de sa plage, et ce qui n'est pas compté.
    Outside,
}

/// L'adresse d'une ligne, et qui l'a.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot<'a> {
    /// L'adresse, ou la première d'un trou.
    pub address: Option<IpAddr>,
    /// L'équipement qui l'a.
    pub device: Option<&'a ObjectId>,
    /// Le port, si elle est à un port.
    pub port: Option<&'a ObjectId>,
}

/// À quoi ressemble une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Une adresse, et qui l'a.
    Address,
    /// Ce que l'on peut prendre, ou une autre plage : plus pâle.
    Pale,
    /// Ce qui est à vérifier.
    Warning,
    /// Un titre.
    Title,
}

/// Une ligne, prête à écrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// À quoi elle ressemble.
    pub kind: Kind,
    /// À gauche : l'adresse, ou un mot qui en tient lieu. Vide pour un titre et une alerte.
    pub address: String,
    /// Vrai si c'est bien une adresse, à écrire en chasse fixe.
    pub is_address: bool,
    /// Le nom, ou le titre, ou la phrase.
    pub name: String,
    /// Ce qui le suit, plus pâle.
    pub note: String,
    /// À droite : la page, ou combien sont libres.
    pub end: String,
    /// L'équipement où elle mène.
    pub holder: Option<Holder>,
    /// L'adresse que l'on copie.
    pub copied: Option<IpAddr>,
}

impl Told {
    /// Tel que le dit le lecteur d'écran.
    pub fn spoken(&self) -> String {
        let parts = [&self.address, &self.name, &self.note, &self.end];
        let parts: Vec<&str> = parts
            .into_iter()
            .map(String::as_str)
            .filter(|part| !part.is_empty())
            .collect();
        parts.join(", ")
    }
}

impl Addressing {
    /// Les lignes de ce que l'on ouvre, dans l'ordre des adresses.
    pub fn lines(&self, opened: Opened) -> Vec<Line> {
        match opened {
            Opened::Range(range) => self
                .ranges
                .get(range)
                .map_or_else(Vec::new, |own| inside(range, &own.content)),
            Opened::Outside => self.outside(),
        }
    }

    /// L'adresse de cette ligne et qui l'a : de quoi la retrouver après un changement du schéma, où son rang n'est plus le même.
    pub fn spot(&self, line: Line) -> Spot<'_> {
        let (address, holder) = match line {
            Line::Taken { range, taken, holder } => {
                let own = self
                    .ranges
                    .get(range)
                    .and_then(|own| own.content.taken.get(taken));
                let holder = own.zip(holder).and_then(|(own, holder)| own.holders.get(holder));
                (own.map(|own| own.address), holder.copied())
            }
            Line::Gap { range, gap } => {
                let own = self.ranges.get(range).and_then(|own| own.content.gaps.get(gap));
                (own.map(|own| own.0), None)
            }
            Line::Doubt { range, doubt } => {
                let own = self
                    .ranges
                    .get(range)
                    .and_then(|own| own.content.doubts.get(doubt));
                (
                    own.map(|own| own.first),
                    own.and_then(|own| written_on(own.place)),
                )
            }
            Line::Stray(rank) => {
                let own = self.strays.get(rank);
                (own.map(|own| own.address), own.map(|own| own.holder))
            }
            Line::Left(rank) => {
                let own = self.uncounted.get(rank);
                let holder = own.and_then(|own| own.source.holder());
                (own.and_then(|own| own.address), holder)
            }
            _ => (None, None),
        };
        let device = holder.and_then(|own| self.document.devices().get(own.device));
        let port = holder.and_then(|own| own.port);
        let port = device
            .zip(port)
            .and_then(|(device, port)| device.interfaces.get(port));
        Spot {
            address,
            device: device.map(|own| &own.id),
            port: port.map(|own| &own.id),
        }
    }

    fn outside(&self) -> Vec<Line> {
        let mut all: Vec<Line> = (0..self.strays.len())
            .flat_map(|rank| [Line::Stray(rank), Line::Why(rank)])
            .collect();
        if !self.uncounted.is_empty() {
            all.push(Line::Uncounted);
            for rank in 0..self.uncounted.len() {
                self.add_left(rank, &mut all);
            }
        }
        all
    }

    /// Une adresse pas comptée, et son doublon.
    pub(super) fn add_left(&self, rank: usize, all: &mut Vec<Line>) {
        all.push(Line::Left(rank));
        let clashes = self.uncounted[rank].clashes.len();
        all.extend((0..clashes).map(|clash| Line::LeftDouble(rank, clash)));
    }

    /// Ce que dit cette ligne. `asked` : ce que l'on cherche.
    pub fn tell(&self, line: Line, asked: &str) -> Option<Told> {
        let empty = Told {
            kind: Kind::Address,
            address: String::new(),
            is_address: true,
            name: String::new(),
            note: String::new(),
            end: String::new(),
            holder: None,
            copied: None,
        };
        let warning = |name: String| Told {
            kind: Kind::Warning,
            name,
            ..empty.clone()
        };
        let content = |range: usize| self.ranges.get(range).map(|range| &range.content);
        Some(match line {
            Line::Taken { range, taken, holder } => {
                let own = content(range)?.taken.get(taken)?;
                let holder = holder.and_then(|holder| own.holders.get(holder)).copied();
                let said = holder.map(|holder| self.holder(holder)).unwrap_or_default();
                // Dans une recherche, on lit dans quel VLAN ; dans sa plage, on le sait déjà.
                let note = if asked.is_empty() {
                    if own.is_gateway {
                        texts::GATEWAY.to_owned()
                    } else {
                        said.port
                    }
                } else {
                    texts::place(self.ranges.get(range)?)
                };
                let (name, note) = if holder.is_none() {
                    (texts::NOBODY.to_owned(), note)
                } else {
                    (said.name, note)
                };
                Told {
                    address: own.address.to_string(),
                    name,
                    note,
                    end: said.pages,
                    holder,
                    copied: Some(own.address),
                    ..empty
                }
            }
            Line::Double { range, taken, clash } => {
                warning(self.double(content(range)?.taken.get(taken)?.clashes.get(clash)?))
            }
            Line::Gap { range, gap } => {
                let (first, last) = *content(range)?.gaps.get(gap)?;
                let count = (key(last).1 - key(first).1).saturating_add(1);
                Told {
                    kind: Kind::Pale,
                    address: if first == last {
                        first.to_string()
                    } else {
                        format!("{first} à {last}")
                    },
                    end: texts::free(count, first.is_ipv6()),
                    copied: Some(first),
                    ..empty
                }
            }
            Line::Doubt { range, doubt } => {
                let own = content(range)?.doubts.get(doubt)?;
                let note = texts::mentioned(self, own.place);
                let told = Told {
                    holder: written_on(own.place),
                    copied: Some(own.first),
                    ..empty
                };
                if own.first == own.last {
                    Told {
                        address: own.first.to_string(),
                        name: texts::TO_CHECK.to_owned(),
                        note,
                        ..told
                    }
                } else {
                    // Une suite prend toute la largeur : ce que l'on en dit va au bout.
                    Told {
                        address: format!("{} à {}", own.first, own.last),
                        end: texts::to_check(&note),
                        ..told
                    }
                }
            }
            Line::Nested { range, nested } => {
                let subnet = content(range)?.nested.get(nested)?;
                let own = self.ranges.iter().find(|range| range.subnet == *subnet)?;
                Told {
                    kind: Kind::Pale,
                    address: subnet.to_string(),
                    name: texts::apart(own),
                    ..empty
                }
            }
            Line::Stray(rank) => {
                let own = self.strays.get(rank)?;
                let said = self.holder(own.holder);
                Told {
                    address: own.address.to_string(),
                    name: said.name,
                    note: said.port,
                    end: said.pages,
                    holder: Some(own.holder),
                    copied: Some(own.address),
                    ..empty
                }
            }
            Line::Why(rank) => warning(texts::why(self, self.strays.get(rank)?)),
            Line::Uncounted => Told {
                kind: Kind::Title,
                name: texts::UNCOUNTED.to_owned(),
                note: crate::texts::count(self.uncounted.len()),
                ..empty
            },
            Line::Left(rank) => {
                let own = self.uncounted.get(rank)?;
                let holder = own.source.holder();
                let said = holder.map(|holder| self.holder(holder)).unwrap_or_default();
                let name = match own.source {
                    Source::Holder(_) => said.name,
                    Source::Vlan(rank) => texts::of_vlan(self.document.vlans().get(rank)?),
                    Source::Gateway { others, .. } => texts::and_others(said.name, others),
                };
                Told {
                    // « 10.0.60.5 » en chiffres ; « DHCP » en lettres.
                    address: kyf_model::one_line(&own.text),
                    is_address: own.address.is_some(),
                    name,
                    note: texts::reason(own),
                    end: said.pages,
                    holder,
                    copied: own.address,
                    ..empty
                }
            }
            Line::LeftDouble(rank, clash) => {
                warning(self.double(self.uncounted.get(rank)?.clashes.get(clash)?))
            }
            Line::Count(count) => Told {
                kind: Kind::Title,
                name: texts::found(count),
                note: format!("« {asked} »"),
                ..empty
            },
            Line::Asked(address) => {
                let (name, note, is_free) = texts::asked(self, address);
                Told {
                    address: address.to_string(),
                    name: name.to_owned(),
                    note,
                    copied: is_free.then_some(address),
                    ..empty
                }
            }
        })
    }

    /// « En double : PC-101 et PC-201. »
    fn double(&self, devices: &[usize]) -> String {
        let names = devices
            .iter()
            .filter_map(|rank| self.document.devices().get(*rank));
        let ids: Vec<_> = names.map(|device| device.id.clone()).collect();
        format!("En double : {}.", crate::review::listed(&self.document, &ids))
    }

    /// Le nom de celui-ci, son port et ses pages.
    pub(super) fn holder(&self, own: Holder) -> Said {
        let Some(device) = self.document.devices().get(own.device) else {
            return Said::default();
        };
        let port = own.port.and_then(|port| device.interfaces.get(port));
        let pages = if self.document.page_count() > 1 {
            texts::pages(&self.document, device)
        } else {
            String::new()
        };
        Said {
            name: crate::review::name(device),
            port: port.map_or_else(String::new, |port| kyf_model::one_line(&port.name)),
            pages,
        }
    }
}

impl Source {
    /// L'équipement où mène une ligne.
    fn holder(self) -> Option<Holder> {
        match self {
            Self::Holder(holder) => Some(holder),
            Self::Vlan(_) => None,
            Self::Gateway { device, .. } => Some(Holder { device, port: None }),
        }
    }
}

/// L'équipement sur lequel c'est écrit.
fn written_on(place: Mentioned) -> Option<Holder> {
    match place {
        Mentioned::Device(device) => Some(Holder { device, port: None }),
        Mentioned::Vlan(_) | Mentioned::Text(_) => None,
    }
}

/// Ce que l'on dit de celui qui a une adresse.
#[derive(Default)]
pub(super) struct Said {
    pub name: String,
    pub port: String,
    /// Vide s'il n'y a qu'une page : elle n'apprend rien.
    pub pages: String,
}

/// Ce que l'on trouve à un endroit d'une plage.
enum Part {
    Taken(usize),
    Gap(usize),
    Doubt(usize),
    Nested(usize),
}

/// Ses adresses, ses trous, celles à vérifier et les plages qu'elle contient, mêlés dans l'ordre.
fn inside(range: usize, own: &Content) -> Vec<Line> {
    let taken = own.taken.iter().enumerate();
    let taken = taken.map(|(rank, one)| (key(one.address), Part::Taken(rank)));
    let gaps = own.gaps.iter().enumerate();
    let gaps = gaps.map(|(rank, gap)| (key(gap.0), Part::Gap(rank)));
    let nested = own.nested.iter().enumerate();
    let nested = nested.map(|(rank, one)| (one.ends().0, Part::Nested(rank)));
    let doubts = own.doubts.iter().enumerate();
    let doubts = doubts.map(|(rank, one)| (key(one.first), Part::Doubt(rank)));
    let mut parts: Vec<_> = taken.chain(gaps).chain(nested).chain(doubts).collect();
    parts.sort_by_key(|(at, _)| *at);
    let mut all = Vec::with_capacity(parts.len());
    for (_, part) in parts {
        match part {
            Part::Taken(taken) => add_taken(range, taken, own, &mut all),
            Part::Gap(gap) => all.push(Line::Gap { range, gap }),
            Part::Doubt(doubt) => all.push(Line::Doubt { range, doubt }),
            Part::Nested(nested) => all.push(Line::Nested { range, nested }),
        }
    }
    all
}

/// Une adresse prise : une ligne pour chacun de ceux qui l'ont, puis ses doublons.
pub(super) fn add_taken(range: usize, taken: usize, own: &Content, all: &mut Vec<Line>) {
    let Some(one) = own.taken.get(taken) else { return };
    let holders = (0..one.holders.len()).map(Some);
    let nobody = one.holders.is_empty().then_some(None);
    all.extend(
        holders
            .chain(nobody)
            .map(|holder| Line::Taken { range, taken, holder }),
    );
    all.extend((0..one.clashes.len()).map(|clash| Line::Double { range, taken, clash }));
}
