//! Cacher les adresses d'un schéma que l'on présente. Devant un public, rien ne se relit avant de partir : ce qui ressemble à une adresse
//! s'efface aussi, même si cela peut être autre chose. Un fichier exporté, lui, le signale et laisse choisir.

use super::written::{folded, like_addresses};
use super::{Hidden, Mask, Stand};
use crate::exporting::Unmade;
use kyf_model::Document;

/// Ce qui se lit à la place d'une adresse, dans un texte.
pub const VEIL: &str = "adresse masquée";

/// Le même schéma, sans aucune adresse : celles des équipements et des ports s'en vont avec leur ligne ; dans un texte, [`VEIL`] les
/// remplace, adresses matérielles comprises.
///
/// # Errors
/// Un schéma déjà presque trop gros, que ces mots font déborder.
pub fn without_addresses(document: &Document) -> Result<Document, Unmade> {
    let mut mask = Mask::new(
        document,
        Hidden {
            names: false,
            addresses: true,
        },
    );
    mask.veils = true;
    mask.document(document, &|| false)
}

impl Mask {
    /// Ce qui s'écrit à la place d'une valeur.
    pub(super) fn written(&self, stand: Stand) -> String {
        match stand {
            Stand::Address(_) if self.veils => VEIL.to_owned(),
            _ => stand.text(),
        }
    }

    /// Ce texte, dont les adresses connues sont déjà parties, sans ce qui ressemble encore à une adresse.
    pub(super) fn veiled(&self, text: String) -> String {
        let (signs, places) = folded(&text);
        let all = like_addresses(&signs, &self.starts);
        if all.is_empty() {
            return text;
        }
        let (mut out, mut from) = (String::with_capacity(text.len()), 0);
        for own in all {
            out.push_str(&text[places[from]..places[own.start]]);
            out.push_str(VEIL);
            from = own.end;
        }
        out.push_str(&text[places[from]..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn veil(text: &str) -> String {
        let mut mask = Mask::new(
            &Document::new("", Vec::new(), Vec::new()).unwrap(),
            Hidden {
                names: false,
                addresses: true,
            },
        );
        mask.veils = true;
        mask.text(text)
    }

    #[test]
    fn une_adresse_de_toute_sorte_s_efface_d_un_texte() {
        for (text, wanted) in [
            ("vers 10.0.99.1/24, porte", "vers adresse masquée, porte"),
            ("vers 2001:db8:77::1 puis", "vers adresse masquée puis"),
            ("carte 02:00:5E:10:00:01.", "carte adresse masquée."),
            ("carte 02-00-5e-10-00-01", "carte adresse masquée"),
            ("carte 0200.5e10.0001", "carte adresse masquée"),
            ("10.0.0.1, 10.0.0.2", "adresse masquée, adresse masquée"),
            // Un bout d'adresse aussi.
            ("sur 192.168.7", "sur adresse masquée"),
            ("10.0.0.x", "adresse masquée"),
            ("rien à cacher, baie 12-04", "rien à cacher, baie 12-04"),
            ("version 1.2.3, port 1/0/24", "version 1.2.3, port 1/0/24"),
        ] {
            assert_eq!(veil(text), wanted, "{text}");
        }
    }

    /// Chaque écriture d'une adresse matérielle, seule puis dans un nom.
    #[test]
    fn une_adresse_materielle_s_efface_dans_toutes_ses_ecritures() {
        for card in [
            "02:00:5e:10:00:01",
            "02-00-5E-10-00-01",
            "02 00 5e 10 00 01",
            "02.00.5e.10.00.01",
            "02_00_5e_10_00_01",
            "0200.5e10.0001",
            "0200-5E10-0001",
            "0200:5e10:0001",
            "0200 5e10 0001",
            "02005e-100001",
            "02005E-100001",
            "02005e:100001",
            "02005e.100001",
            "02005e 100001",
            "02005e100001",
            "02005E100001",
            "0x02005e100001",
            "0X02005E100001",
            "0x02005e-100001",
            // macOS n'écrit pas les zéros.
            "2:0:5e:10:0:1",
            // Que des chiffres : ce qui contient aussi de quoi lire une adresse IP, et des fabricants courants.
            "10-20-30-40-50-60",
            "00005e-005301",
            "00005e005301",
            "000000005301",
            "525400123456",
            // Une baie de stockage.
            "02-00-5e-ff-fe-10-00-01",
            "02005efffe100001",
        ] {
            for (before, after) in [
                ("", ""),
                ("carte ", "."),
                ("SW-", "-B"),
                ("SW-Core_", "_2"),
                ("MAC", ""),
                ("mac=", ","),
                ("Interface:", ""),
                ("(", ")"),
            ] {
                let text = format!("{before}{card}{after}");
                assert_eq!(veil(&text), format!("{before}{VEIL}{after}"), "{text}");
            }
        }
        // Collée à un mot ou à un nombre, il peut en rester un signe du mot, jamais de l'adresse.
        for (text, wanted) in [
            ("SW02005e100001", "SWadresse masquée"),
            ("SWac5e02100001", "SWadresse masquée"),
            ("Core02005e-100001", "Coreadresse masquée"),
            ("SW02-00-5e-10-00-01", "SWadresse masquée"),
            ("SWac-5e-02-10-00-01", "SWadresse masquée"),
            ("port102-00-5e-10-00-01", "port1adresse masquée"),
            ("SW-02:00:5e:ff:fe:10:00:01", "SW-adresse masquée"),
            ("MAC02:00:5e:ff:fe:10:00:01", "Madresse masquée"),
            ("Code-02-00-5e-10-00-01", "Code-adresse masquée"),
            ("02:00:5e:10:00:01eth0", "adresse masquéeeth0"),
            ("02005e100001port", "adresse masquéeport"),
            ("MAC 123456789012", "MAC adresse masquée"),
            ("2001:0db8:0001:0002", "adresse masquée"),
            ("2001:db8:0:0:1:2:3", "adresse masquée"),
        ] {
            assert_eq!(veil(text), wanted, "{text}");
        }
    }

    /// Un fichier exporté garde les adresses matérielles : la fenêtre d'export ne promet que les adresses IP.
    #[test]
    fn un_export_garde_les_adresses_materielles() {
        let hidden = Hidden {
            names: true,
            addresses: true,
        };
        let mut mask = Mask::new(&Document::new("", Vec::new(), Vec::new()).unwrap(), hidden);
        for text in ["SW 02:00:5e:10:00:01", "SW 02005e-100001", "SW 02005e100001"] {
            assert_eq!(mask.text(text), text);
        }
    }

    /// Un mot, une date, un numéro de client ou de téléphone restent.
    #[test]
    fn un_mot_ou_un_nombre_de_douze_signes_reste() {
        for text in [
            "202701011230",
            "Sauvegarde 202701011230",
            "Client 450122880012",
            "Client 450122-880012",
            "+33 612345678901",
            "Baie12345678901",
            "2027010112Echo",
            "Café20270101",
            "Façade-202701",
            "Façade 202701",
            "abcdefabcdef",
            "Façade-Décade",
            "distribution",
            "SW-Etage12-B2",
            "Baie 1200 1300 1400",
            "à 10:20:30",
            // Une empreinte est plus longue qu'une adresse.
            "d41d8cd98f00b204e9800998ecf8427e",
        ] {
            assert_eq!(veil(text), text);
        }
    }
}
