// Les cas fabriqués pour les textes des étiquettes : interfaces, débits, VLAN, agrégats et câbles parallèles.

import { FORMES, Plan } from "./plan.mjs";

const VLANS = [
  { id: "v_10", numero: 10, nom: "Utilisateurs", couleur: "#1f62b0", sousReseaux: [] },
  { id: "v_20", numero: 20, nom: "Serveurs", couleur: "#6a3fb0", sousReseaux: [] },
  { id: "v_30", numero: 30, nom: "Voix", couleur: "#a35a00", sousReseaux: [] },
  { id: "v_40", numero: 40, nom: "Invités", sousReseaux: [] },
];
const acces = (numero) => ({ mode: "acces", ...(numero ? { acces: numero } : {}) });
const trunk = (tagues, natif) => ({ mode: "trunk", ...(natif ? { natif } : {}), ...(tagues ? { tagues } : {}) });
const hybride = (tagues, natif) => ({ mode: "hybride", ...(natif ? { natif } : {}), ...(tagues ? { tagues } : {}) });
const LONGUE = "10,20,30,40,50-60,70,80,90,100-120,200";

/** Des paires d'équipements empilées, une par ligne : `relier(rang, a, b)` pose les câbles de chacune. */
function lignes(titre, reglages, cas) {
  const p = new Plan(titre, { vlans: VLANS, ...reglages });
  cas.forEach((relier, k) => {
    const a = p.poser(`d_${k}a`, "switch-coeur", 0, k * 160);
    const b = p.poser(`d_${k}b`, "switch", 420, k * 160);
    relier(p, a, b);
  });
  return p.schema;
}

/** Un câble entre deux interfaces nommées. */
const cable = (na, nb, ra = {}, rb = ra, reste = {}) => (p, a, b) =>
  p.cabler(a, b, { pa: p.interface(a, na, ra), pb: p.interface(b, nb, rb), ...reste });

/** Des câbles parallèles : pour chacun, ses deux noms, ses réglages d'interface, puis les siens. */
const cables = (...tous) => (p, a, b) => {
  for (const [na, nb, reglage = {}, reste = {}] of tous) cable(na, nb, reglage, reglage, reste)(p, a, b);
};

/** Un agrégat sur un équipement : ses interfaces nommées ; rend leurs identifiants. */
function agreger(p, equipement, nom, noms, { vlan, ...reste } = {}) {
  const membres = noms.map((n) => p.interface(equipement, n, reste));
  const { agregats } = p.schema;
  agregats.push({ id: `a_${agregats.length + 1}`, equipement, nom, mode: "lacp", membres, ...(vlan ? { vlan } : {}) });
  return membres;
}

const DIX = { vitesse: 10_000 };
const suite = (debut, de, a) => Array.from({ length: a - de + 1 }, (_, k) => `${debut}${de + k}`);

const VLAN_DIVERS = [
  cable("G1/0/1", "eth0", { vlan: acces(10) }),
  // Un VLAN sans couleur, et un que le schéma ne déclare pas.
  cable("G1/0/2", "eth0", { vlan: acces(40) }),
  cable("G1/0/3", "eth0", { vlan: acces(77) }),
  // Un seul bout a son VLAN, et c'est le second.
  cable("G1/0/4", "eth0", { vlan: acces() }, { vlan: acces(20) }),
  cable("G1/0/5", "eth0", {}, { vlan: acces(30) }),
  cable("G1/0/6", "G0/1", { vlan: trunk("20,99") }),
  cable("G1/0/7", "G0/1", { vlan: trunk("10,20,30-40", 1) }),
  // Un trunk sans VLAN, un trunk qui n'a que son natif, un trunk d'un seul côté.
  cable("G1/0/8", "G0/1", { vlan: trunk() }),
  cable("G1/0/9", "G0/1", { vlan: trunk("", 99) }),
  cable("G1/0/10", "G0/1", { vlan: trunk("20") }, { vlan: acces(20) }),
  // Les deux bouts ne disent pas la même chose : le premier parle.
  cable("G1/0/11", "G0/1", { vlan: trunk("20,30") }, { vlan: trunk("10") }),
  cable("G1/0/12", "G0/1", { vlan: trunk(LONGUE, 1) }),
  cable("G1/0/13", "eth0", { vlan: hybride("20,30", 10) }),
  cable("G1/0/14", "eth0", { vlan: hybride("", 10) }),
  cable("G1/0/15", "eth0"),
  // Deux câbles de formes différentes disent la même chose : une seule fois.
  (p, a, b) => {
    cable("G1/0/16", "eth0", { vlan: acces(10) }, { vlan: acces(10) }, { forme: "droite" })(p, a, b);
    cable("G1/0/17", "eth1", { vlan: acces(10) }, { vlan: acces(10) }, { forme: "courbe" })(p, a, b);
  },
];

const AGREGATS = [
  // Un câble pour quatre interfaces de chaque côté.
  (p, a, b) => {
    const [pa] = agreger(p, a, "Po12", suite("G1/0/", 1, 4), { ...DIX, vlan: trunk("20,99", 1) });
    const [pb] = agreger(p, b, "Trk1", ["1/1", "1/2", "2/1", "2/2"], { ...DIX, vlan: trunk("20,99", 1) });
    p.cabler(a, b, { pa, pb });
  },
  // Un agrégat d'un seul côté.
  (p, a, b) => {
    const [pa] = agreger(p, a, "Po2", ["G1/0/1", "G1/0/3", "G1/0/2", "G1/0/9"], { ...DIX, vlan: acces(10) });
    p.cabler(a, b, { pa, pb: p.interface(b, "team0", { vitesse: 1_000, vlan: acces(10) }) });
  },
  // Un câble par interface, et des débits différents ; l'agrégat n'a pas de VLAN, ses interfaces si.
  (p, a, b) => {
    const pa = agreger(p, a, "Po3", suite("G1/0/", 1, 3), DIX);
    const pb = agreger(p, b, "Po3", ["LAN", "WAN", "DMZ"], { vlan: trunk("30") });
    pa.forEach((port, k) => p.cabler(a, b, { pa: port, pb: pb[k], ...(k === 1 ? { debit: 1_000 } : {}) }));
  },
  // Un câble par interface, tous au même débit, et l'autre bout sans agrégat.
  (p, a, b) => {
    const pa = agreger(p, a, "LACP serveurs", suite("G1/0/", 7, 10), DIX);
    pa.forEach((port, k) => p.cabler(a, b, { pa: port, pb: p.interface(b, `vmnic${3 - k}`, DIX) }));
  },
  // Un agrégat d'une seule interface, et un câble ordinaire à côté.
  (p, a, b) => {
    const [pa] = agreger(p, a, "Po5", ["G1/0/1"], DIX);
    p.cabler(a, b, { pa, pb: p.interface(b, "eth0") });
    cable("G1/0/2", "eth1", { ...DIX, vlan: acces(20) })(p, a, b);
  },
];
const DOUZE = (p, a, b) => {
  const [pa] = agreger(p, a, "Po48", suite("G1/0/", 1, 12), DIX);
  const [pb] = agreger(p, b, "Po48", suite("G2/0/", 1, 12), DIX);
  p.cabler(a, b, { pa, pb });
};

const PARALLELES = [
  // Montantes des deux côtés, même débit, même VLAN.
  cables(...[1, 2, 3].map((n) => [`1/${n}`, `G0/${n}`, { ...DIX, vlan: trunk("10,20") }])),
  // Descendantes des deux côtés.
  cables(...[3, 2, 1].map((n) => [`1/${n}`, `G0/${n}`, { vitesse: 1_000, vlan: acces(10) }])),
  // L'une monte, l'autre descend : elles se croisent.
  cables(...[1, 2, 3].map((n) => [`1/${n}`, `G0/${4 - n}`, DIX])),
  // Un trou, un désordre, un débit différent.
  cables(["1/1", "G0/3", DIX], ["1/4", "G0/1", DIX], ["1/2", "G0/2", { vitesse: 100 }]),
  // Trois réglages, dont un sans VLAN : chacun dit ses ports.
  cables(
    ["1/1", "1/1", { vlan: acces(10) }],
    ["1/2", "1/2", { vlan: acces(10) }],
    ["1/5", "G0/5", { vlan: trunk("20,99") }],
    ["1/6", "1/6"],
  ),
  // Un seul réglage écrit, mais pas par tous : il dit quand même ses ports.
  cables(["1/1", "eth0", { vlan: acces(20) }], ["1/2", "eth1"]),
  // Le même texte, mais un câble posé dans l'autre sens.
  (p, a, b) => {
    const port = (id, nom) => p.interface(id, nom, { vitesse: 2_500, vlan: acces(30) });
    p.cabler(a, b, { pa: port(a, "1/1"), pb: port(b, "eth0") });
    p.cabler(b, a, { pa: port(b, "eth1"), pb: port(a, "1/2") });
  },
  // Une liste de VLAN trop longue derrière ses ports, et des couleurs égales pour deux textes.
  cables(["1/1", "eth0", { vlan: trunk(LONGUE) }], ["1/2", "eth1", { vlan: trunk("10") }], ["1/3", "eth2", { vlan: trunk(LONGUE) }]),
];

/** Le même essai pour les trois tracés, et des câbles debout. */
function debout(titre, reglages = {}) {
  const p = new Plan(titre, { vlans: VLANS, ...reglages });
  FORMES.forEach((forme, k) => {
    for (const [rang, retour] of [false, true].entries()) {
      const a = p.poser(`d_${k}${rang}a`, "switch-coeur", k * 700 + rang * 350, 0);
      const b = p.poser(`d_${k}${rang}b`, "switch", k * 700 + rang * 350 + 60, 380);
      const ports = [
        ["1/1", "G0/1", { ...DIX, vlan: acces(10) }],
        ["1/2", "G0/2", { ...DIX, vlan: acces(20) }],
        ["1/3", "G0/3", { ...DIX, vlan: acces(10) }],
      ];
      const [x, y] = retour ? [b, a] : [a, b];
      for (const [na, nb, reglage] of ports) cable(na, nb, reglage, reglage, { forme })(p, x, y);
    }
  });
  return p.schema;
}

const PROPRES = [
  // Chaque choix, seul sur son câble.
  ...["aucun", "ports", "nom", "tout"].map((libelles) => cable("1/1", "eth0", { ...DIX, vlan: acces(10) }, undefined, { libelles, nom: "Rocade" })),
  // Dans un groupe, un câble qui a son choix parle pour lui.
  cables(
    ["1/1", "eth0", { ...DIX, vlan: acces(10) }],
    ["1/2", "eth1", { ...DIX, vlan: acces(10) }, { libelles: "ports" }],
    ["1/3", "eth2", { ...DIX, vlan: acces(10) }],
    ["1/4", "eth3", { ...DIX, vlan: acces(10) }, { libelles: "aucun" }],
  ),
  // Un choix sur deux câbles : il n'en reste qu'un, donc pas de groupe.
  cables(["1/1", "eth0", { vlan: acces(20) }], ["1/2", "eth1", { vlan: acces(20) }, { libelles: "ports" }]),
];

const vlanDe = (r, k) => r.etiquettes.cables[k]?.vlan;
const ports = (r) => r.etiquettes.cables.flatMap((c) => c.ports).filter(Boolean);

export const CAS_ETIQUETTES = [
  {
    nom: "etiquettes-vlan",
    construire: () => lignes("VLAN des câbles", {}, VLAN_DIVERS),
    verifier: (r) =>
      vlanDe(r, 0).couleur === "#1f62b0" &&
      vlanDe(r, 1).couleur === null &&
      vlanDe(r, 11).entier !== null &&
      vlanDe(r, 12) === null &&
      r.etiquettes.cables.filter((c) => c.vlan?.texte === "Access · U 10").length === 2,
  },
  {
    nom: "etiquettes-vlan-partout",
    construire: () => lignes("VLAN de tous les câbles", { affichage: { vlans: true } }, VLAN_DIVERS),
    verifier: (r) => vlanDe(r, 12).texte === "U 10 · T 20,30" && vlanDe(r, 13).couleur === "#1f62b0",
  },
  {
    nom: "etiquettes-vlan-masques",
    construire: () => lignes("VLAN masqués", { affichage: { vlans: false } }, [...VLAN_DIVERS, ...AGREGATS, ...PARALLELES]),
    verifier: (r) => r.etiquettes.cables.every((c) => c.vlan === null),
  },
  {
    nom: "etiquettes-agregats",
    construire: () => lignes("Agrégats", {}, AGREGATS),
    verifier: (r) => ports(r).some(([t]) => t === "Trk1 (1/1–2, 2/1–2)") && !ports(r).some(([t]) => t.includes("×")),
  },
  {
    nom: "etiquettes-agregats-debits",
    construire: () => lignes("Agrégats et leur débit", { affichage: { debitFaisceaux: true } }, [...AGREGATS, DOUZE]),
    verifier: (r) => ports(r).some(([t]) => t === "Po12 (G1/0/1–4) · 4×10G"),
  },
  {
    nom: "etiquettes-paralleles",
    construire: () => lignes("Câbles parallèles", {}, PARALLELES),
    verifier: (r) => ports(r).some((t) => t.length === 3) && r.etiquettes.cables.some((c) => c.vlan?.rang === 1),
  },
  {
    nom: "etiquettes-paralleles-debits",
    construire: () => lignes("Câbles parallèles et leur débit", { affichage: { debitFaisceaux: true } }, PARALLELES),
    verifier: (r) => ports(r).some(([t]) => t === "1/1–3 · 3×10G") && ports(r).some((t) => t.length === 3 && t[0].endsWith(" · 10G")),
  },
  {
    nom: "etiquettes-paralleles-debout",
    construire: () => debout("Câbles parallèles, de haut en bas"),
    verifier: (r) => new Set(ports(r).map((t) => t.join())).size >= 2 && r.etiquettes.cables.filter((c) => c.vlan?.rang === 1).length === 6,
  },
  {
    nom: "etiquettes-ports-masques",
    construire: () => lignes("Interfaces masquées", { affichage: { ports: false } }, [...PARALLELES, ...PROPRES]),
    verifier: (r) => ports(r).length > 0 && r.etiquettes.cables.every((c) => !c.vlan || c.vlan.rang === null),
  },
  {
    nom: "etiquettes-reglages-propres",
    construire: () => lignes("Câbles qui ont leurs réglages", {}, PROPRES),
    verifier: (r) => r.etiquettes.cables[0].ports.every((t) => t === null) && r.etiquettes.cables[1].ports.every(Boolean),
  },
  {
    nom: "etiquettes-epure",
    construire: () => lignes("Étiquettes réduites", { affichage: { densite: "epure" } }, [...VLAN_DIVERS, ...AGREGATS, ...PARALLELES, ...PROPRES]),
    verifier: (r) => r.etiquettes.cables.some((c) => c.vlan?.texte === "Po12 ↔ Trk1 · Trunk"),
  },
  {
    nom: "etiquettes-epure-sans-vlan",
    construire: () => lignes("Étiquettes réduites, sans VLAN", { affichage: { densite: "epure", vlans: false, ports: false } }, [...VLAN_DIVERS, ...AGREGATS]),
    verifier: (r) => r.etiquettes.cables.some((c) => c.vlan?.texte === "Po12 ↔ Trk1"),
  },
  {
    nom: "etiquettes-detaillees",
    construire: () => lignes("Étiquettes détaillées", { affichage: { densite: "detaille" } }, [...VLAN_DIVERS, ...AGREGATS, ...PROPRES]),
    verifier: (r) => ports(r).length > 20,
  },
  {
    nom: "etiquettes-noms",
    construire: () => {
      const schema = lignes("Noms d'interfaces et débits", {}, [
        cable("", "", DIX),
        cable("Étage-1/prise n° 4", "Liaison à l'œuvre — côté cour", { vitesse: 2_500 }),
        cable("TenGigabitEthernet1/0/1", "GigabitEthernet1/0/24", DIX),
        // Le plus lent des deux ports, un seul port qui a son débit, le débit du câble.
        cable("1/1", "eth0", { vitesse: 1_000 }, { vitesse: 100 }),
        cable("1/1", "eth0", {}, { vitesse: 40_000 }),
        cable("1/1", "eth0", DIX, DIX, { debit: 1_150 }),
        cable("1/1", "eth0"),
        cable("Te1/1", "Te1/1", { vitesse: 10_000_000 }),
        // Une interface qui a trois câbles : une seule étiquette.
        (p, a, b) => {
          const pa = p.interface(a, "Accès", { multiConnexion: true, vitesse: 1_000 });
          for (const nom of ["WAN1", "WAN2"]) p.cabler(a, b, { pa, pb: p.interface(b, nom) });
          p.cabler(p.poser("d_8c", "pare-feu", 420, 8 * 160 + 90), a, { pb: pa });
        },
      ]);
      const equipement = (id) => schema.equipements.find((e) => e.id === id);
      Object.assign(equipement("d_0a"), { nom: "Cœur d'étage", gestion: { adresse: "10.0.99.1/24" } });
      const adresses = [{ adresse: "10.0.20.11", prefixe: 24 }, { adresse: "10.0.30.11" }];
      equipement("d_0b").interfaces[0].adresses = adresses;
      equipement("d_1a").interfaces[0].adresses = [adresses[1]];
      equipement("d_1b").interfaces[0].adresses = [{ adresse: "2001:db8::11", prefixe: 64 }];
      return schema;
    },
    verifier: (r) => r.etiquettes.equipements.filter((e) => e.adresse).length === 4 && ports(r).some(([t]) => t.startsWith("?")),
  },
  {
    nom: "etiquettes-adresses-masquees",
    construire: () => {
      const schema = lignes("Adresses masquées", { affichage: { adresses: false } }, [cable("1/1", "eth0")]);
      schema.equipements[0].gestion = { adresse: "10.0.99.1/24" };
      return schema;
    },
    verifier: (r) => r.etiquettes.equipements.every((e) => e.adresse === null),
  },
  {
    nom: "etiquettes-zeros-de-tete",
    construire: () =>
      lignes("Des numéros qui commencent par zéro", {}, [
        (p, a, b) => p.cabler(a, b, { pa: agreger(p, a, "Po1", ["eth08", "eth09", "eth10"])[0], pb: p.interface(b, "bond0") }),
        cables(["01", "01"], ["02", "02"]),
      ]),
    verifier: (r) => ports(r).some(([t]) => t === "Po1 (eth8–10)"),
  },
];
