use super::*;
use std::time::Instant;

/// 2 000 équipements et 400 plages : le calcul se fait sur un autre fil, mais il ne doit pas traîner pour autant.
#[test]
fn un_grand_reseau_se_lit_vite() {
    let devices = (0..2_000_usize)
        .map(|rank| {
            let own = pc(
                &format!("PC-{rank}"),
                &format!(
                    "10.{}.{}.{}/24",
                    rank % 400 / 250,
                    rank % 400 % 250,
                    rank / 400 + 10
                ),
            );
            with_port(own, "eth0", PortNature::Physical, "fd12:3456::1/48")
        })
        .collect();
    let vlans = (0..400_usize)
        .map(|rank| {
            let subnet = format!("10.{}.{}.0/24", rank / 250, rank % 250);
            vlan(rank as u16 + 1, &format!("Zone {rank}"), &[&subnet])
        })
        .collect();
    let document = document(devices, Vec::new(), vlans);
    let start = Instant::now();
    let own = Addressing::new(&document);
    let took = start.elapsed();
    assert_eq!(own.ranges.len(), 401);
    assert!(own.ranges[..400].iter().all(|range| range.content.free == 249));
    // Sans optimisation, et sur une machine occupée.
    assert!(took.as_secs_f64() < 2.0, "{took:?}");
}
