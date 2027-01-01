//! La façade d'un équipement : qui est au-dessus de qui.

use crate::{device, document, id, port};
use kyf_app::details::{Front, front, port_list};
use kyf_model::Interface;
use std::ops::RangeInclusive;

/// La façade d'un équipement qui a ces ports, dans cet ordre.
fn of(names: &[String]) -> Front {
    let ports = names.iter().enumerate();
    let ports = ports.map(|(rank, name)| Interface {
        id: id(&format!("p{rank}")),
        ..port(name, 0, None)
    });
    let document = document(vec![device("core", ports.collect())], vec![], vec![]);
    let list = port_list(&document, &id("core"));
    let front = front(&list.lines);
    // Chaque port y est une fois, quoi qu'il arrive.
    let sockets = front.series.iter().flat_map(|series| &series.columns);
    let sockets = sockets.flat_map(|column| column.ports.iter().flatten());
    let mut ranks: Vec<usize> = sockets.chain(&front.names).map(|socket| socket.line).collect();
    ranks.sort_unstable();
    assert_eq!(ranks, (0..names.len()).collect::<Vec<_>>(), "{names:?}");
    front
}

fn series(start: &str, numbers: RangeInclusive<u32>) -> Vec<String> {
    numbers.map(|number| format!("{start}{number}")).collect()
}

fn names(all: &[&str]) -> Vec<String> {
    all.iter().map(ToString::to_string).collect()
}

/// Les deux rangées de ce bloc : « . » pour une place vide, « | » avant un petit espace.
fn rows(front: &Front, which: usize) -> [String; 2] {
    [0, 1].map(|row: usize| {
        let columns = front.series[which].columns.iter();
        let parts = columns.map(|column| {
            let text = column.ports[row].as_ref().map_or(".", |socket| &*socket.text);
            format!("{}{text}", if column.is_apart { "| " } else { "" })
        });
        parts.collect::<Vec<_>>().join(" ")
    })
}

fn alone(front: &Front) -> Vec<&str> {
    front.names.iter().map(|socket| &*socket.text).collect()
}

#[test]
fn le_numero_donne_la_place() {
    let front = of(&series("1/", 1..=16));
    assert_eq!(rows(&front, 0), ["1 3 5 7 9 11 | 13 15", "2 4 6 8 10 12 | 14 16"]);
    assert!(alone(&front).is_empty());
    let mut some = series("1/", 1..=12);
    some.retain(|name| !["1/1", "1/2", "1/5"].contains(&name.as_str()));
    assert_eq!(rows(&of(&some), 0), [". 3 . 7 9 11", ". 4 6 8 10 12"]);
    // 0 au-dessus de 1, chez ceux qui comptent depuis 0.
    assert_eq!(
        rows(&of(&series("0/0/", 0..=11)), 0),
        ["0 2 4 6 8 10", "1 3 5 7 9 11"]
    );
}

/// 0 est au-dessus de 1 si la série compte depuis 0, donc finit par un impair. Sinon, il passe devant, et les impairs restent en haut.
#[test]
fn un_port_0_ne_retourne_pas_les_rangees() {
    for last in [23, 47] {
        let found = rows(&of(&series("0/", 0..=last)), 0);
        assert!(found[0].starts_with("0 2 4 6 8 10 | 12"), "{found:?}");
        assert!(found[1].starts_with("1 3 5 7 9 11 | 13"), "{found:?}");
    }
    let front = of(&series("1/", 0..=16));
    assert_eq!(
        rows(&front, 0),
        ["0 | 1 3 5 7 9 11 | 13 15", ". | 2 4 6 8 10 12 | 14 16"]
    );
    let small = of(&series("1/", 0..=8));
    assert_eq!(
        (small.series[0].rows, &*rows(&small, 0)[0]),
        (1, "0 | 1 2 3 4 5 6 7 8")
    );
    assert_eq!(rows(&of(&series("1/", 0..=6)), 0)[0], "0 1 2 3 4 5 6");
    assert_eq!(rows(&of(&names(&["1/0", "1/24"])), 0), ["0 | .", ". | 24"]);
}

#[test]
fn chaque_serie_a_son_bloc() {
    let all = [
        series("Gi1/0/", 1..=4),
        series("gi2/0/", 1..=4),
        series("Te1/0/", 49..=50),
    ]
    .concat();
    let front = of(&all);
    let found: Vec<&str> = front.series.iter().map(|series| &*series.name).collect();
    assert_eq!(found, ["Gi1/0", "gi2/0", "Te1/0"]);
    // Le premier montant d'un switch s'appelle souvent 49 : rien n'est vide avant lui.
    assert_eq!(rows(&front, 2), ["49", "50"]);
    let all = [series("", 1..=9), series("lan", 1..=2)].concat();
    assert_eq!(of(&all).series[0].name, "Ports");
}

#[test]
fn des_numeros_eloignes_se_rapprochent() {
    let far = [series("1/", 1..=10), series("1/", 4_000..=4_001)].concat();
    assert_eq!(rows(&of(&far), 0), ["1 3 5 7 9 | . 4001", "2 4 6 8 10 | 4000 ."]);
    // Douze ports absents à la suite gardent leur place ; quatorze, non.
    let gap = |from| [series("1/", 1..=10), series("1/", from..=from + 1)].concat();
    assert_eq!(rows(&of(&gap(23)), 0)[0], "1 3 5 7 9 . | . . . . . 23");
    assert_eq!(rows(&of(&gap(25)), 0)[0], "1 3 5 7 9 | 25");
    // Un port sur treize : plus de vides que de ports, tout se serre.
    let thin: Vec<String> = (0..20).map(|rank| format!("1/{}", 1 + 13 * rank)).collect();
    assert_eq!(of(&thin).series[0].columns.len(), 20);
    let last = of(&[series("1/", 1..=9), names(&["1/4294967295", "1/99999999999"])].concat());
    assert_eq!(alone(&last), ["1/99999999999"]);
}

#[test]
fn les_ports_sans_numero_se_rangent_a_leur_nom() {
    let all = [
        series("lan", 1..=8),
        names(&["wan", "mgmt0", "1", "lan01", "", "Port 3 du haut"]),
    ]
    .concat();
    let front = of(&all);
    assert_eq!(front.series.len(), 1);
    // Seul de sa série, ou un numéro déjà pris : son nom entier le distingue.
    let mut own = alone(&front);
    own.sort_unstable();
    assert_eq!(own, ["1", "Port 3 du haut", "lan01", "mgmt0", "sans nom", "wan"]);
}

/// Le plus grand numéro de la série décide, pas le nombre de ports.
#[test]
fn jusqu_a_huit_une_seule_rangee() {
    let one = |names: &[String]| {
        let front = of(names);
        assert_eq!(front.series[0].rows, 1, "{names:?}");
        rows(&front, 0)[0].clone()
    };
    assert_eq!(one(&series("1/", 1..=8)), "1 2 3 4 5 6 7 8");
    assert_eq!(one(&series("0/", 0..=7)), "0 1 2 3 4 5 6 7");
    assert_eq!(one(&names(&["1/1", "1/2", "1/8"])), "1 2 . . . . . 8");
    assert_eq!(one(&series("GigabitEthernet", 1..=5)), "1 2 3 4 5");
    for names in [series("1/", 1..=9), series("0/", 0..=9), series("1/", 7..=9)] {
        assert_eq!(of(&names).series[0].rows, 2, "{names:?}");
    }
    // Six ports qui restent d'un switch de 24.
    let front = of(&[series("1/", 1..=4), series("1/", 23..=24)].concat());
    assert_eq!(front.series[0].rows, 2);
    assert_eq!(rows(&front, 0), ["1 3 | 23", "2 4 | 24"]);
    // Chaque série compte pour elle.
    let front = of(&[series("Gi1/0/", 1..=24), series("Te1/0/", 1..=4)].concat());
    assert_eq!(
        front.series.iter().map(|one| one.rows).collect::<Vec<_>>(),
        [2, 1]
    );
    assert_eq!(rows(&front, 1)[0], "1 2 3 4");
    let front = of(&[series("Gi1/0/", 1..=4), series("Te1/0/", 1..=4)].concat());
    assert_eq!(front.series.len(), 2);
    assert_eq!(of(&[]), Front::default());
}

/// Quelques prises qui portent des mots : chacune à son nom, sur une rangée.
#[test]
fn un_petit_pare_feu_ecrit_ses_noms() {
    let wall = ["wan", "lan1", "lan2", "x1", "mgmt"];
    let front = of(&names(&wall));
    assert_eq!((front.series.len(), alone(&front)), (0, wall.to_vec()));
    assert_eq!(alone(&of(&names(&["eno1"]))), ["eno1"]);
    // Trop long pour une prise, ou une série de plus de huit : les numéros reviennent.
    let long = [series("GigabitEthernet", 1..=4), names(&["mgmt"])].concat();
    assert_eq!(of(&long).series.len(), 1);
    assert_eq!(of(&names(&["lan1", "lan2", "lan24", "wan"])).series[0].rows, 2);
}
