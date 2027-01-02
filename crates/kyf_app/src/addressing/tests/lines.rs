use super::*;

fn office() -> Addressing {
    own(
        vec![
            pc("PC-101", "10.0.10.101/24"),
            with_port(pc("PC-201", ""), "eth0", PortNature::Physical, "10.0.10.101/24"),
            through(pc("PC-102", "10.0.10.102/24"), "10.0.10.1"),
            pc("SRV-Web", "10.0.20.11/24"),
            pc("SRV-Fichiers", "10.0.20.12/24"),
            pc("Tel-202", "DHCP"),
            pc("Imprimante-2", "10.0.60.5"),
        ],
        vec![
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
            vlan(20, "Serveurs", &["10.0.20.0/24"]),
        ],
    )
}

/// Chaque ligne, comme le lecteur d'écran la dit.
fn spoken(own: &Addressing, lines: &[Line], asked: &str) -> Vec<String> {
    lines
        .iter()
        .map(|line| own.tell(*line, asked).unwrap().spoken())
        .collect()
}

#[test]
fn une_plage_ouverte_montre_ses_adresses_et_ses_trous() {
    let own = office();
    assert_eq!(
        spoken(&own, &own.lines(Opened::Range(0)), ""),
        [
            "10.0.10.1, Aucun équipement, passerelle",
            "10.0.10.2 à 10.0.10.100, 99 libres",
            "10.0.10.101, PC-101",
            "10.0.10.101, PC-201, eth0",
            "En double : PC-101 et PC-201.",
            "10.0.10.102, PC-102",
            "10.0.10.103 à 10.0.10.254, 152 libres",
        ]
    );
    assert!(own.lines(Opened::Range(9)).is_empty());
}

#[test]
fn une_plage_dans_une_autre_tient_sa_place() {
    let own = own(
        vec![pc("PC-1", "10.0.11.9")],
        vec![
            vlan(12, "Ateliers", &["10.0.10.0/23"]),
            vlan(10, "Bureaux", &["10.0.10.0/24"]),
        ],
    );
    assert_eq!(
        spoken(&own, &own.lines(Opened::Range(1)), ""),
        [
            "10.0.10.0/24, Plage de Bureaux, VLAN 10",
            "10.0.11.0 à 10.0.11.8, 9 libres",
            "10.0.11.9, PC-1",
            "10.0.11.10 à 10.0.11.254, 245 libres",
        ]
    );
    assert_eq!(texts::warnings(&own, &own.ranges[1]), ["Chevauche le 10"]);
    assert_eq!(texts::warnings(&own, &own.ranges[0]), ["Chevauche le 12"]);
}

#[test]
fn ce_qui_n_est_pas_compte_se_lit_avec_sa_raison() {
    let own = office();
    assert_eq!(
        spoken(&own, &own.lines(Opened::Outside), ""),
        [
            "Pas comptées, 2",
            "DHCP, Tel-202",
            "10.0.60.5, Imprimante-2, sans masque"
        ]
    );
    assert_eq!(
        texts::outside(&own),
        Some(("Pas comptées", "2 adresses".to_owned(), false))
    );
}

#[test]
fn une_adresse_hors_de_sa_plage_dit_pourquoi() {
    let own = super::reading::crossed("10.0.20.77", |port| within(port, 10));
    assert_eq!(
        spoken(&own, &own.lines(Opened::Outside), ""),
        [
            "10.0.20.77, PC-1",
            "Branché sur le VLAN 10, dont les plages sont 10.0.10.0/24 et 10.0.11.0/24. L'adresse est dans celle de Serveurs, VLAN 20."
        ]
    );
    assert_eq!(
        texts::outside(&own),
        Some(("Hors de leur plage", "1 adresse".to_owned(), true))
    );
}

#[test]
fn la_recherche_repond_a_une_adresse_un_nom_et_un_vlan() {
    let own = office();
    let found = |text: &str| spoken(&own, &own.search(text), text.trim());
    assert_eq!(
        found("srv"),
        [
            "2 adresses, « srv »",
            "10.0.20.11, SRV-Web, Serveurs",
            "10.0.20.12, SRV-Fichiers, Serveurs"
        ]
    );
    // Un numéro de VLAN passe avant les noms qui ont les mêmes chiffres.
    assert_eq!(found("20")[1..3], found("srv")[1..]);
    for text in ["Serveurs", "10.0.20.0/24", "10.0.20."] {
        assert_eq!(found(text)[1..], found("srv")[1..], "{text}");
    }
    assert_eq!(
        found(" 10.0.10.57 "),
        ["10.0.10.57, Libre sur ce schéma, Dans Bureaux, 10.0.10.0/24"]
    );
    assert_eq!(
        found("10.0.10.101/24")[1..],
        [
            "10.0.10.101, PC-101, Bureaux",
            "10.0.10.101, PC-201, Bureaux",
            "En double : PC-101 et PC-201."
        ]
    );
    // Prise, même si personne ne la porte.
    assert_eq!(found("10.0.10.1")[1..], ["10.0.10.1, Aucun équipement, Bureaux"]);
    // Écrite sans masque, hors de toute plage : elle n'est pas libre pour autant.
    assert_eq!(found("10.0.60.5")[1..], ["10.0.60.5, Imprimante-2, sans masque"]);
    assert_eq!(
        found("10.9.9.9"),
        ["10.9.9.9, Pas sur ce schéma, Dans aucune de ses plages"]
    );
    assert_eq!(
        found("10.0.10.255"),
        ["10.0.10.255, Adresse de diffusion, Dans Bureaux, 10.0.10.0/24"]
    );
    assert_eq!(found("dhcp")[1..], ["DHCP, Tel-202"]);
    assert_eq!(found("rien du tout"), ["Aucune adresse, « rien du tout »"]);
    assert!(own.search("  ").is_empty());
}

#[test]
fn les_textes_du_tableau() {
    let own = office();
    assert_eq!(texts::summary(&own), "2 plages · 1 point à vérifier");
    assert_eq!(texts::room(&own.ranges[0]), "254 adresses, 251 libres");
    assert_eq!(texts::short(&own.ranges[0]), "3 prises · 251 libres");
    assert_eq!(texts::gateway(&own.ranges[0]), ("10.0.10.1".to_owned(), true));
    assert_eq!(texts::gateway(&own.ranges[1]), ("pas notée".to_owned(), false));
    assert_eq!(
        texts::spoken(&own, &own.ranges[0]),
        "VLAN 10, Bureaux, 10.0.10.0/24, passerelle 10.0.10.1, 3 prises, 251 libres, prochaine libre 10.0.10.2, 1 en double"
    );
    assert_eq!(texts::amount(16_777_213, false), "16\u{202f}777\u{202f}213");
    assert_eq!(texts::amount(1 << 64, true), "plus d'un million");
    assert_eq!(
        texts::copied_table(&own).to_string(),
        "2 plages copiées, à coller dans un tableur."
    );
}

/// Ce que l'on colle dans un tableur ne s'y calcule pas.
#[test]
fn le_tableau_copie_n_a_pas_de_formule() {
    let own = own(
        vec![pc("PC-1", "10.0.10.1/24")],
        vec![vlan(10, "=1+1\tx", &["10.0.10.0/24"])],
    );
    let table = own.table();
    let lines: Vec<&str> = table.split("\r\n").collect();
    assert_eq!(
        lines[0],
        "VLAN\tNom\tPlage\tPasserelle\tPrises\tLibres\tProchaine libre\tÀ vérifier"
    );
    assert_eq!(lines[1], "10\t'=1+1 x\t10.0.10.0/24\t\t1\t253\t10.0.10.2\t");
}
