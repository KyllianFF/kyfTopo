//! Une plage d'adresses, en IPv4 ou en IPv6. Tout s'y calcule par ses deux bouts : jamais une adresse après l'autre.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Une adresse en nombre. Le premier est vrai en IPv6 : les deux familles ne se mêlent pas.
pub(super) type Key = (bool, u128);

pub(super) fn key(address: IpAddr) -> Key {
    match address {
        IpAddr::V4(own) => (false, own.to_bits().into()),
        IpAddr::V6(own) => (true, own.to_bits()),
    }
}

pub(super) fn address((is_six, bits): Key) -> IpAddr {
    if is_six {
        Ipv6Addr::from_bits(bits).into()
    } else {
        Ipv4Addr::from_bits(bits as u32).into()
    }
}

/// Une plage : `10.0.10.0/24`. Deux plages sont l'une dans l'autre, ou n'ont rien en commun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Subnet {
    is_six: bool,
    /// Sa première adresse, celle du réseau.
    network: u128,
    /// Son masque, en nombre de bits.
    prefix: u32,
}

impl Subnet {
    /// Celle de cette adresse, avec ce masque. `None` si le masque est trop long.
    pub fn of(address: IpAddr, prefix: u32) -> Option<Self> {
        let (is_six, bits) = key(address);
        let hosts = hosts(is_six, prefix)?;
        Some(Self {
            is_six,
            network: bits & !hosts,
            prefix,
        })
    }

    fn hosts(self) -> u128 {
        hosts(self.is_six, self.prefix).unwrap_or(0)
    }

    /// Son masque, en nombre de bits.
    pub fn prefix(self) -> u32 {
        self.prefix
    }

    /// Vrai en IPv6.
    pub fn is_six(self) -> bool {
        self.is_six
    }

    /// Ses deux bouts, réseau et diffusion compris.
    pub(super) fn ends(self) -> (Key, Key) {
        let last = self.network | self.hosts();
        ((self.is_six, self.network), (self.is_six, last))
    }

    /// Le premier et le dernier que l'on peut donner à une machine. Un lien à deux, `/31` ou `/127`, emploie les deux siens.
    pub(super) fn usable(self) -> (Key, Key) {
        let ((_, mut first), (_, mut last)) = self.ends();
        if last - first > 1 {
            first += 1;
            last -= u128::from(!self.is_six);
            // « 0.x.x.x » et la boucle locale d'IPv6 ne se donnent pas.
            if self.network == 0 {
                if self.is_six {
                    first = first.max(2);
                } else if last > 0x00ff_ffff {
                    first = 0x0100_0000;
                }
            }
        }
        ((self.is_six, first), (self.is_six, last))
    }

    /// Combien d'adresses elle a pour des machines.
    pub fn room(self) -> u128 {
        let ((_, first), (_, last)) = self.usable();
        (last - first).saturating_add(1)
    }

    /// Vrai si cette adresse y est, celles du réseau et de la diffusion comprises.
    pub fn has(self, address: IpAddr) -> bool {
        self.has_key(key(address))
    }

    pub(super) fn has_key(self, key: Key) -> bool {
        let (first, last) = self.ends();
        (first..=last).contains(&key)
    }

    /// Vrai si cette adresse peut y être celle d'une machine.
    pub(super) fn gives(self, key: Key) -> bool {
        let (first, last) = self.usable();
        (first..=last).contains(&key)
    }

    /// Vrai si cette autre plage y est toute, même si c'est la même.
    pub fn holds(self, other: Self) -> bool {
        self.prefix <= other.prefix && self.has_key((other.is_six, other.network))
    }
}

/// Les bits d'une adresse qui disent la machine. `None` si le masque est trop long.
fn hosts(is_six: bool, prefix: u32) -> Option<u128> {
    let most = if is_six { 128 } else { 32 };
    let free = u32::checked_sub(most, prefix)?;
    Some(u128::MAX.checked_shr(128 - free).unwrap_or(0))
}

impl fmt::Display for Subnet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", address((self.is_six, self.network)), self.prefix)
    }
}
