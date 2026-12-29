// Les cas fabriqués. Chacun montre une difficulté, et vérifie lui-même qu'il la montre bien : un cas qui ne
// déclenche pas ce qu'il annonce ne protège rien.

import { reseau } from "./reseaux.mjs";
import { Plan, troisFormes } from "./plan.mjs";

const tous = (cables, condition) => cables.length > 0 && cables.every(condition);
const formes = (r) => r.cables.map((c) => c.route?.forme ?? "-").join();
const pontsDe = (c) => (c.chemins ?? []).join(" ").split(" A6 6 ").length - 1;

/** `nombre` câbles parallèles, une paire d'équipements par tracé ; `retourner(k)` : ce câble part de l'autre bout. */
const paralleles = (nombre, retourner = () => false) =>
  troisFormes(`${nombre} câbles parallèles`, (p, forme, x, rang) => {
    const haut = p.poser(`d_${rang}h`, "switch-coeur", x, 0);
    const bas = p.poser(`d_${rang}b`, "switch", x + 150, 260);
    for (let k = 0; k < nombre; k++) p.cabler(...(retourner(k) ? [bas, haut] : [haut, bas]), { forme });
  }).schema;

/** Un agrégat de `ports` ports, une paire d'équipements par tracé. */
const agregat = (ports) =>
  troisFormes(`Agrégat de ${ports} ports`, (p, forme, x, rang) => {
    const haut = p.poser(`d_${rang}h`, "switch-coeur", x, 0);
    const bas = p.poser(`d_${rang}b`, "switch", x + 150, 260);
    p.cablerAgregat(haut, bas, ports, { forme, support: "fibre-multimode" });
  }).schema;

export const CAS = [
  {
    nom: "droit",
    construire() {
      const p = new Plan("Câbles droits");
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "routeur", 300, 0);
      p.poser("d_c", "serveur", 0, 250);
      p.poser("d_d", "pc", 430, 170);
      p.cabler("d_a", "d_b");
      p.cabler("d_a", "d_c");
      p.cabler("d_d", "d_a");
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => !c.coude && !c.courbe && c.route === null && c.trace.length === 2),
  },
  {
    nom: "coude-meme-rangee",
    construire() {
      const p = new Plan("À angle, même rangée", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "routeur", 301, 40);
      p.poser("d_c", "switch", 0, 300);
      p.poser("d_d", "serveur", 300, 300);
      // 56 pixels d'écart, c'est déjà une autre rangée.
      p.poser("d_e", "pc", 0, 600);
      p.poser("d_f", "nas", 300, 656);
      p.cabler("d_a", "d_b");
      p.cabler("d_c", "d_d");
      p.cabler("d_e", "d_f");
      return p.schema;
    },
    verifier: (r) => formes(r) === "z-horizontal,z-horizontal,z-vertical",
  },
  {
    nom: "coude-deux-rangees",
    construire() {
      const p = new Plan("À angle, deux rangées", { cablesCoudes: true });
      p.poser("d_a", "switch-coeur", 0, 0);
      p.poser("d_b", "switch", -260, 200);
      p.poser("d_c", "switch", 0, 200);
      p.poser("d_d", "switch", 261, 201);
      for (const bas of ["d_b", "d_c", "d_d"]) p.cabler("d_a", bas);
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.route.forme === "z-vertical") && r.cables[1].trace.length === 2,
  },
  {
    nom: "l-force-par-un-obstacle",
    construire() {
      const p = new Plan("Un L pour contourner un équipement", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 400, 300);
      p.poser("d_obstacle", "switch-coeur", 200, 150);
      p.cabler("d_a", "d_b");
      return p.schema;
    },
    verifier: (r) => formes(r) === "l-vertical",
  },
  {
    // Le même obstacle, et un autre sur le premier L : reste le L horizontal, vu depuis les deux bouts.
    nom: "l-dans-les-deux-sens",
    construire() {
      const p = new Plan("Un L horizontal, et son retour", { cablesCoudes: true });
      for (const [rang, x] of [0, 700].entries()) {
        const a = p.poser(`d_${rang}a`, "switch", x, 0);
        const b = p.poser(`d_${rang}b`, "serveur", x + 400, 300);
        p.poser(`d_${rang}o`, "switch-coeur", x + 200, 150);
        p.poser(`d_${rang}p`, "routeur", x, 200);
        p.cabler(...(rang === 0 ? [a, b] : [b, a]));
      }
      return p.schema;
    },
    verifier: (r) => formes(r) === "l-horizontal,l-vertical",
  },
  {
    // Quatre câbles dont les paliers tombent au même endroit. +16 et −16 coûtent d'avance autant : les gênes tranchent,
    // et à égalité jusqu'au bout, la première route essayée.
    nom: "couts-egaux",
    construire() {
      const p = new Plan("Paliers confondus et coûts égaux", { cablesCoudes: true });
      for (let k = 0; k < 4; k++) {
        p.poser(`d_${k}h`, "switch", k * 100, 0);
        p.poser(`d_${k}b`, "switch", k * 100 + 300, 240);
        p.cabler(`d_${k}h`, `d_${k}b`);
      }
      return p.schema;
    },
    verifier: (r) => r.cables[0].route.milieu === 0 && r.cables.some((c) => c.route.milieu === 16) && r.cables.some((c) => c.route.milieu === -16),
  },
  {
    nom: "passages-droit",
    construire() {
      const p = new Plan("Points de passage, câbles droits");
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 400, 200);
      p.poser("d_c", "routeur", 0, 400);
      p.poser("d_d", "pc", 400, 400);
      p.cabler("d_a", "d_b", { points: [{ x: 200, y: 0 }] });
      p.cabler("d_c", "d_d", { points: [{ x: 100, y: 300 }, { x: 200, y: 450 }, { x: 300, y: 330.5 }] });
      // Le premier point est sous l'icône du départ.
      p.cabler("d_b", "d_a", { points: [{ x: 405, y: 195 }, { x: 250, y: 260 }] });
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.trace.length).join() === "3,5,4",
  },
  {
    nom: "passages-coude",
    construire() {
      const p = new Plan("Points de passage, câbles à angle", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 400, 200);
      p.poser("d_c", "routeur", 0, 400);
      p.poser("d_d", "pc", 400, 400);
      p.cabler("d_a", "d_b", { points: [{ x: 220, y: 60 }] });
      p.cabler("d_c", "d_d", { points: [{ x: 120, y: 330 }, { x: 260, y: 470 }] });
      // Points alignés avec les équipements, point en double, et un demi-tour.
      p.cabler("d_a", "d_c", { points: [{ x: 0, y: 150 }, { x: 0, y: 150 }, { x: 0, y: 260 }] });
      p.cabler("d_c", "d_d", { points: [{ x: 200, y: 400 }, { x: 200, y: 520 }, { x: 200, y: 440 }] });
      p.cabler("d_b", "d_a", { points: [{ x: 60, y: 200 }, { x: 60, y: -80 }] });
      // Autant de côté que de haut : vertical d'abord.
      p.cabler("d_a", "d_d", { points: [{ x: 150, y: 150 }] });
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.coude && c.route === null && c.chemins.length === 1),
  },
  {
    nom: "passages-courbe",
    construire() {
      const p = new Plan("Points de passage, câbles courbes", { cablesCourbes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 400, 200);
      p.poser("d_c", "routeur", 0, 400);
      p.poser("d_d", "pc", 400, 400);
      p.cabler("d_a", "d_b", { points: [{ x: 200, y: -60 }] });
      p.cabler("d_c", "d_d", { points: [{ x: 100, y: 300 }, { x: 200, y: 470 }, { x: 300, y: 330 }] });
      // Six points : chaque morceau garde au moins six pas.
      p.cabler("d_d", "d_b", { points: [1, 2, 3, 4, 5, 6].map((k) => ({ x: 460 + (k % 2) * 40, y: 400 - k * 28 })) });
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.courbe && c.route === null && c.trace.length > 20),
  },
  {
    // Un agrégat à points de passage : ses traits suivent des rails, coins compris.
    nom: "passages-et-agregat",
    construire: () =>
      troisFormes("Agrégat à points de passage", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch-coeur", x, 0);
        const b = p.poser(`d_${rang}b`, "switch", x + 200, 260);
        p.cablerAgregat(a, b, 3, { forme, points: [{ x: x + 20, y: 140 }, { x: x + 160, y: 90 }] });
        // Un demi-tour : le point où le câble revient sur ses pas n'a pas de coin.
        const c = p.poser(`d_${rang}c`, "switch", x, 500);
        const d = p.poser(`d_${rang}d`, "serveur", x + 80, 640);
        p.cablerAgregat(c, d, 2, { forme, points: [{ x: x + 220, y: 500 }, { x: x + 80, y: 500 }] });
      }).schema,
    verifier: (r) => r.cables.map((c) => c.brins.length).join() === "3,2,3,2,3,2",
  },
  {
    nom: "palier-axe-y",
    construire() {
      const p = new Plan("Palier posé à la main, horizontal", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 260, 220);
      p.poser("d_c", "switch", 600, 0);
      p.poser("d_d", "serveur", 860, 220);
      p.cabler("d_a", "d_b", { palier: { axe: "y", position: 70 } });
      // Au-dessus des deux équipements, et deux câbles côte à côte sur le même palier.
      p.cabler("d_c", "d_d", { palier: { axe: "y", position: -90.5 } });
      p.cabler("d_c", "d_d", { palier: { axe: "y", position: -90.5 } });
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.route.forme === "z-vertical" && c.route.palier !== undefined),
  },
  {
    nom: "palier-axe-x",
    construire() {
      const p = new Plan("Palier posé à la main, vertical", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 260, 220);
      p.poser("d_c", "switch", 600, 0);
      p.poser("d_d", "serveur", 860, 220);
      p.cabler("d_a", "d_b", { palier: { axe: "x", position: 70 } });
      p.cabler("d_c", "d_d", { palier: { axe: "x", position: 960 } });
      // Dans l'autre sens, sur le même palier.
      p.cabler("d_d", "d_c", { palier: { axe: "x", position: 960 } });
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.route.forme === "z-horizontal" && c.route.palier !== undefined),
  },
  {
    // Un câble libre évite ceux dont le tracé est imposé : ils sont posés d'abord, même écrits après lui.
    nom: "traces-imposes-d-abord",
    construire() {
      const p = new Plan("Le câble libre évite les tracés imposés", { cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 300, 200);
      p.poser("d_c", "switch", 0, 420);
      p.poser("d_d", "serveur", 300, -200);
      p.cabler("d_a", "d_b");
      p.cabler("d_c", "d_d", { palier: { axe: "y", position: 100 } });
      return p.schema;
    },
    verifier: (r) => r.cables[0].route.milieu !== 0 || r.cables[0].route.forme !== "z-vertical",
  },
  {
    nom: "courbure-par-defaut",
    construire() {
      const p = new Plan("Câbles courbes, courbure par défaut", { cablesCourbes: true });
      p.poser("d_centre", "switch", 0, 0);
      const autour = [[300, 0], [-300, 0], [0, 250], [0, -250], [220, 180], [-220, -180], [-220, 180], [900, 500], [70, 20]];
      autour.forEach(([x, y], k) => {
        const e = p.poser(`d_${k}`, "pc", x, y);
        p.cabler(...(k % 2 === 0 ? ["d_centre", e] : [e, "d_centre"]));
      });
      // Presque vertical : la courbe penche du côté de la droite, pas du bas.
      p.cabler("d_centre", p.poser("d_presque", "pc", 1, 400));
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.courbe && c.chemins === null),
  },
  {
    nom: "courbure-a-la-main",
    construire() {
      const p = new Plan("Câbles courbes, courbure réglée", { cablesCourbes: true });
      [60, -60, 0, 0.5, -310.7].forEach((courbure, k) => {
        const a = p.poser(`d_${k}a`, "switch", 0, k * 200);
        const b = p.poser(`d_${k}b`, "routeur", 320, k * 200 + 40);
        p.cabler(...(k % 2 === 0 ? [a, b] : [b, a]), { courbure });
      });
      return p.schema;
    },
    verifier: (r) => tous(r.cables, (c) => c.courbe),
  },
  { nom: "paralleles-2", construire: () => paralleles(2), verifier: (r) => r.cables.length === 6 && tous(r.cables, (c) => Math.abs(c.ecart) === 8) },
  { nom: "paralleles-3", construire: () => paralleles(3), verifier: (r) => r.cables.length === 9 && r.cables.some((c) => c.ecart === 16) },
  { nom: "paralleles-8", construire: () => paralleles(8), verifier: (r) => r.cables.length === 24 && r.cables.some((c) => Math.abs(c.ecart) === 56) },
  {
    nom: "paralleles-sens-inverse",
    construire: () => paralleles(4, (k) => k % 2 === 1),
    verifier: (r) => r.cables.length === 12 && new Set(r.cables.slice(0, 4).map((c) => Math.sign(c.ecart))).size === 2,
  },
  { nom: "agregat-2-ports", construire: () => agregat(2), verifier: (r) => tous(r.cables, (c) => c.brins.length === 2 && c.cercle && c.epaisseur === 2.4) },
  { nom: "agregat-4-ports", construire: () => agregat(4), verifier: (r) => tous(r.cables, (c) => c.brins.length === 4) },
  { nom: "agregat-12-ports", construire: () => agregat(12), verifier: (r) => tous(r.cables, (c) => c.brins.length === 8) },
  {
    // Un câble par port de l'agrégat : ils se serrent sous un seul cercle, porté par le premier.
    nom: "agregat-de-plusieurs-cables",
    construire: () =>
      troisFormes("Agrégat dessiné port par port", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch-coeur", x, 0);
        const b = p.poser(`d_${rang}b`, "switch", x + 150, 260);
        const [pa, pb] = [p.agreger(a, 3), p.agreger(b, 3)];
        for (let k = 0; k < 3; k++) p.cabler(a, b, { pa: pa[k], pb: pb[k], forme });
      }).schema,
    verifier: (r) => r.cables.filter((c) => c.cercle).length === 3 && tous(r.cables, (c) => c.brins === null && c.epaisseur === 2),
  },
  {
    // Une courbe est symétrique : ses deux plus longs segments ont la même longueur au dernier chiffre près, et c'est
    // ce chiffre, donc la formule de la longueur, qui dit à quel bout se pose le cercle.
    nom: "agregat-courbe-cercle-au-bout",
    construire() {
      const p = new Plan("Agrégats courbes : le cercle est au bout", { cablesCourbes: true });
      const places = [[148, 403], [222, 311], [150, 260], [37, 402], [-148, 403], [-222, 311]];
      places.forEach(([x, y], k) => {
        const haut = p.poser(`d_${k}h`, "switch", k * 700, 0);
        const bas = p.poser(`d_${k}b`, "switch", k * 700 + x, y);
        p.cablerAgregat(haut, bas, 2);
      });
      return p.schema;
    },
    verifier: (r) => {
      const bout = (longueur) => (c) => {
        const l = c.trace.slice(1).map((q, i) => longueur(q[0] - c.trace[i][0], q[1] - c.trace[i][1]));
        return l.indexOf(Math.max(...l));
      };
      const [vrai, simple] = [Math.hypot, (x, y) => Math.sqrt(x * x + y * y)].map((f) => r.cables.map(bout(f)));
      return vrai.some((rang, i) => rang !== simple[i]);
    },
  },
  {
    // La clé d'un faisceau suit le sens du câble : celui du milieu, tiré de l'autre bout, a son propre cercle, et ses
    // trois traits puisqu'il y est seul. C'est ce que fait kyfRev, voulu ou non.
    nom: "agregat-cable-retourne",
    construire() {
      const p = new Plan("Un câble d'agrégat tiré dans l'autre sens");
      p.poser("d_a", "switch-coeur", 0, 0);
      p.poser("d_b", "switch", 150, 260);
      const [pa, pb] = [p.agreger("d_a", 3), p.agreger("d_b", 3)];
      p.cabler("d_a", "d_b", { pa: pa[0], pb: pb[0] });
      p.cabler("d_b", "d_a", { pa: pb[1], pb: pa[1] });
      p.cabler("d_a", "d_b", { pa: pa[2], pb: pb[2] });
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => `${c.brins?.length ?? 0}${c.cercle ? "o" : ""}`).join() === "0o,3o,0",
  },
  {
    // Un seul bout en agrégat, un agrégat d'un seul port, un support plus fin que l'épaisseur d'un faisceau.
    nom: "agregat-d-un-seul-cote",
    construire() {
      const p = new Plan("Agrégats incomplets");
      p.poser("d_a", "switch-coeur", 0, 0);
      p.poser("d_b", "serveur", 0, 260);
      p.poser("d_c", "nas", 300, 260);
      p.poser("d_d", "hyperviseur", -300, 260);
      p.cabler("d_a", "d_b", { pa: p.agreger("d_a", 3)[0] });
      p.cablerAgregat("d_c", "d_a", 1, { support: "fibre-monomode" });
      p.cablerAgregat("d_a", "d_d", 2, { support: "console" });
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => `${c.brins?.length ?? 0}/${c.epaisseur}`).join() === "3/2,0/3.5,2/1.5",
  },
  {
    nom: "deux-agregats",
    construire: () =>
      troisFormes("Deux agrégats entre deux mêmes équipements", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch-coeur", x, 0, "grand");
        const b = p.poser(`d_${rang}b`, "switch-coeur", x + 150, 280);
        p.cablerAgregat(a, b, 2, { forme });
        p.cablerAgregat(b, a, 4, { forme });
      }).schema,
    verifier: (r) => tous(r.cables, (c) => c.cercle !== null && c.brins !== null),
  },
  {
    // Les câbles d'un agrégat se regroupent à la place du premier, même s'ils sont écrits entre deux autres.
    nom: "agregat-parmi-des-cables",
    construire() {
      const p = new Plan("Un agrégat mêlé à des câbles ordinaires", { cablesCoudes: true });
      p.poser("d_z", "switch-coeur", 0, 0);
      p.poser("d_m", "switch", 200, 260);
      const [pa, pb] = [p.agreger("d_z", 2), p.agreger("d_m", 2)];
      p.cabler("d_z", "d_m");
      p.cabler("d_z", "d_m", { pa: pa[0], pb: pb[0] });
      p.cabler("d_z", "d_m");
      p.cabler("d_z", "d_m", { pa: pa[1], pb: pb[1] });
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.ecart).join() === "20,4,-20,-4",
  },
  {
    nom: "eventail-petite-icone",
    construire: () =>
      troisFormes("Éventail sur une petite icône", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch-coeur", x, 0, "grand");
        const b = p.poser(`d_${rang}b`, "routeur", x + 60, 240, "petit");
        for (let k = 0; k < 5; k++) p.cabler(a, b, { forme });
        // De loin, et de trop près pour un coude.
        const c = p.poser(`d_${rang}c`, "pc", x + 60, 290, "petit");
        for (let k = 0; k < 3; k++) p.cabler(b, c, { forme });
      }).schema,
    verifier: (r) => r.cables.filter((c) => !c.courbe).some((c) => c.trace.length === 4 || c.trace.length === 6),
  },
  {
    // Des faisceaux larges entre des icônes presque collées : les deux éventails se gênent, ou n'ont plus de place.
    nom: "eventails-serres",
    construire() {
      const p = new Plan("Des éventails qui manquent de place");
      const essais = [
        ["routeur", undefined, "serveur", "petit", 30, 60, 8, "courbe"],
        ["switch-coeur", undefined, "serveur", undefined, 45, 30, 9, "courbe"],
        ["switch", undefined, "telephone-ip", undefined, 5, 5, 5, "courbe"],
        ["switch", "petit", "pc", "petit", 0, 15, 8, "courbe"],
        ["pc", undefined, "pc", "petit", 40, 5, 6, "droite"],
        ["switch-coeur", "grand", "switch-coeur", "petit", 45, 45, 6, "coudee"],
        ["switch", undefined, "serveur", "grand", 30, 80, 4, "droite"],
      ];
      essais.forEach(([typeA, tailleA, typeB, tailleB, dx, dy, nombre, forme], k) => {
        const a = p.poser(`d_${k}a`, typeA, k * 300, 0, tailleA);
        const b = p.poser(`d_${k}b`, typeB, k * 300 + dx, dy, tailleB);
        for (let n = 0; n < nombre; n++) p.cabler(a, b, { forme });
      });
      return p.schema;
    },
    verifier: (r) => r.cables.length === 46,
  },
  {
    nom: "tailles",
    construire: () =>
      troisFormes("Petit, normal, grand", (p, forme, x, rang) => {
        const [petit, normal, grand] = ["petit", undefined, "grand"].map((taille, k) =>
          p.poser(`d_${rang}${k}`, ["switch", "serveur", "routeur"][k], x + k * 110, k * 170, taille),
        );
        p.cabler(petit, normal, { forme });
        p.cabler(normal, grand, { forme });
        p.cabler(grand, petit, { forme });
      }).schema,
    verifier: (r) => r.cables.length === 9,
  },
  {
    // Chaque dessin a sa propre boîte ; un type inconnu prend celle du dessin générique.
    nom: "types-d-equipement",
    construire() {
      const p = new Plan("Un câble vers chaque sorte de dessin");
      p.poser("d_centre", "switch", 0, 0);
      const types = ["routeur", "pare-feu", "modem", "point-acces", "serveur", "hyperviseur", "nas", "san", "pc", "portable", "telephone-ip", "imprimante", "panneau-brassage", "prise-reseau", "onduleur", "internet", "cloud", "machine-virtuelle", "conteneur", "type-inconnu"];
      types.forEach((type, k) => {
        const [x, y] = [((k % 5) - 2) * 170, (k < 10 ? -1 : 1) * (170 + 130 * (Math.floor(k / 5) % 2))];
        p.cabler("d_centre", p.poser(`d_${String(k).padStart(2, "0")}`, type, x, y));
      });
      return p.schema;
    },
    verifier: (r) => r.cables.length === 20,
  },
  {
    nom: "peigne-deux-rangees",
    construire() {
      const p = new Plan("En peigne, deux rangées", { cablesCoudes: true, cablesEnPeigne: true });
      p.poser("d_a", "switch-coeur", 0, 0);
      for (let k = 0; k < 5; k++) p.cabler("d_a", p.poser(`d_p${k}`, "pc", (k - 2) * 160, 200));
      return p.schema;
    },
    verifier: (r) => r.cables.filter((c) => c.route.palier === 72).length === 4,
  },
  {
    nom: "peigne-trois-en-haut",
    construire() {
      const p = new Plan("En peigne, trois équipements en haut", { cablesCoudes: true, cablesEnPeigne: true });
      for (const [id, x] of [["d_c", -240], ["d_a", 0], ["d_b", 240]]) p.poser(id, "switch-coeur", x, 0);
      for (let k = 0; k < 4; k++) {
        const bas = p.poser(`d_s${k}`, "switch", -330 + k * 220, 240);
        for (const haut of ["d_b", "d_c", "d_a"]) p.cabler(...(k % 2 === 0 ? [haut, bas] : [bas, haut]));
      }
      return p.schema;
    },
    verifier: (r) => new Set(r.cables.map((c) => c.route.palier)).size === 3 && tous(r.cables, (c) => c.route.palier !== undefined),
  },
  {
    // Trop de câbles pour dix pixels chacun : ils se partagent la largeur de l'icône du bas.
    nom: "peigne-arrivees-serrees",
    construire() {
      const p = new Plan("En peigne, quatre arrivées sur une petite icône", { cablesCoudes: true, cablesEnPeigne: true });
      p.poser("d_bas", "switch", 0, 260, "petit");
      for (let k = 0; k < 4; k++) p.cabler(p.poser(`d_${k}`, "switch-coeur", (k - 1.5) * 200, 0), "d_bas");
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.route.arrivee).join() === "-13,-4,4,13",
  },
  {
    nom: "peigne-serveur-de-cote",
    construire() {
      const p = new Plan("En peigne, serveurs à côté des cœurs", { cablesCoudes: true, cablesEnPeigne: true });
      p.poser("d_coeur1", "switch-coeur", 0, 0);
      p.poser("d_coeur2", "switch-coeur", 260, 0);
      p.poser("d_srv1", "serveur", -300, -60);
      p.poser("d_srv2", "nas", -300, -160);
      p.poser("d_srv3", "serveur", 560, -60);
      // Le troisième du même côté n'a plus de place sur l'icône du cœur : le choix ordinaire le reprend.
      p.poser("d_srv4", "serveur", -300, -260);
      for (const s of ["d_srv1", "d_srv2", "d_srv3", "d_srv4"]) for (const c of ["d_coeur1", "d_coeur2"]) p.cabler(s, c);
      return p.schema;
    },
    verifier: (r) => r.cables.some((c) => c.route.forme === "l-horizontal" || c.route.forme === "l-vertical"),
  },
  {
    // À égalité, l'ordre vient de localeCompare : d_a avant d_B, à l'inverse de l'ordre des octets.
    nom: "peigne-egalites",
    construire() {
      const p = new Plan("En peigne, égalités départagées par l'identifiant", { cablesCoudes: true, cablesEnPeigne: true });
      // Deux serveurs à la même hauteur, du même côté du cœur : à qui la place la plus proche du milieu ?
      p.poser("d_coeur", "switch-coeur", 0, 0);
      p.poser("d_B", "serveur", -200, -80);
      p.poser("d_a", "serveur", -330, -80);
      p.cabler("d_B", "d_coeur");
      p.cabler("d_a", "d_coeur");
      // Deux équipements l'un au-dessus de l'autre, reliés au même équipement du bas.
      p.poser("d_x", "routeur", 500, 0);
      p.poser("d_Y", "routeur", 500, 150);
      p.poser("d_bas", "switch", 700, 400);
      p.cabler("d_Y", "d_bas");
      p.cabler("d_x", "d_bas");
      return p.schema;
    },
    verifier: (r) => r.cables[0].route.arrivee === -15 && r.cables[2].route.arrivee === 5,
  },
  {
    // Une rangée se reconnaît à Math.round(y) : −0,5 et 0,3 y sont ensemble, −0,6 est dans une autre.
    nom: "peigne-rangee-a-la-demie",
    construire() {
      const p = new Plan("En peigne, une rangée un peu irrégulière", { cablesCoudes: true, cablesEnPeigne: true });
      p.poser("d_a", "switch-coeur", -300, -0.5);
      p.poser("d_b", "switch-coeur", 0, 0.3);
      p.poser("d_c", "switch-coeur", 300, -0.6);
      for (let k = 0; k < 3; k++) p.cabler(`d_${"abc"[k]}`, p.poser(`d_p${k}`, "pc", (k - 1) * 300 + 120, 260));
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.route.palier).join() === "72,86,71",
  },
  {
    // Le palier du peigne passerait sur un équipement : le câble retombe sur le choix ordinaire.
    nom: "peigne-empeche",
    construire() {
      const p = new Plan("En peigne, un palier barré", { cablesCoudes: true, cablesEnPeigne: true });
      p.poser("d_a", "switch-coeur", 0, 0);
      p.poser("d_b", "pc", 320, 260);
      p.poser("d_c", "pc", -160, 260);
      p.poser("d_obstacle", "routeur", 160, 72);
      // Deux rangées trop proches : pas de peigne non plus.
      p.poser("d_d", "switch", -320, -90);
      p.cabler("d_a", "d_b");
      p.cabler("d_a", "d_c");
      p.cabler("d_a", "d_d");
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.route.palier !== undefined).join() === "false,true,false",
  },
  {
    nom: "croisements-avec-ponts",
    construire() {
      const p = new Plan("Des câbles à angle qui se croisent", { cablesCoudes: true });
      p.poser("d_g", "switch", -300, 0);
      p.poser("d_d", "switch", 300, 0);
      p.cabler("d_g", "d_d");
      // Le même câble lu dans l'autre sens : ses ponts tournent de l'autre côté.
      p.poser("d_g2", "switch", -300, 60);
      p.poser("d_d2", "switch", 300, 60);
      p.cabler("d_d2", "d_g2");
      for (const [k, x] of [-150, 0, 150].entries()) {
        p.cabler(p.poser(`d_${k}h`, "routeur", x, -200), p.poser(`d_${k}b`, "pc", x, 240));
      }
      // Un câble droit n'est pas enjambé.
      p.cabler(p.poser("d_x", "pc", 75, -200), p.poser("d_y", "pc", 75, 240), { forme: "droite" });
      return p.schema;
    },
    verifier: (r) => r.cables.map(pontsDe).join() === "3,3,0,0,0,0",
  },
  {
    // Trois verticaux à 8 pixels (un agrégat), un autre à 12, puis à 13 : deux ponts trop proches n'en font qu'un.
    nom: "ponts-trop-serres",
    construire() {
      const p = new Plan("Des ponts trop serrés", { cablesCoudes: true });
      p.poser("d_g", "switch", -300, 0);
      p.poser("d_d", "switch", 300, 0);
      p.cabler("d_g", "d_d");
      p.cablerAgregat(p.poser("d_ah", "switch", -150, -200), p.poser("d_ab", "switch", -150, 200), 3);
      const verticale = (id, x) => p.cabler(p.poser(`d_${id}h`, "pc", x, -200), p.poser(`d_${id}b`, "pc", x, 200));
      verticale("p", 0);
      verticale("q", 12);
      verticale("r", 100);
      verticale("s", 113);
      // À 10 pixels du bout du segment : pas de pont du tout.
      verticale("t", 262);
      return p.schema;
    },
    verifier: (r) => pontsDe(r.cables[0]) === 5,
  },
  {
    // Un câble n'enjambe ni lui-même, ni les autres traits de son agrégat.
    nom: "ponts-sur-soi",
    construire() {
      const p = new Plan("Un agrégat qui fait une boucle", { cablesCoudes: true });
      const a = p.poser("d_a", "switch", 0, 0);
      const b = p.poser("d_b", "switch", 100, 300);
      p.cablerAgregat(a, b, 3, { points: [{ x: 250, y: 0 }, { x: 250, y: 150 }, { x: 100, y: 150 }, { x: 100, y: -100 }, { x: 400, y: -100 }, { x: 400, y: 300 }] });
      return p.schema;
    },
    verifier: (r) => pontsDe(r.cables[0]) === 0 && r.cables[0].trace.length > 6,
  },
  {
    nom: "equipements-confondus",
    construire: () =>
      troisFormes("Deux équipements au même endroit", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch", x, 0);
        const b = p.poser(`d_${rang}b`, "serveur", x, 0);
        p.cabler(a, b, { forme });
        const c = p.poser(`d_${rang}c`, "switch", x, 200);
        const d = p.poser(`d_${rang}d`, "serveur", x, 200);
        p.cabler(c, d, { forme });
        p.cabler(c, d, { forme });
        p.cablerAgregat(p.poser(`d_${rang}e`, "switch", x, 400), p.poser(`d_${rang}f`, "switch", x, 400), 4, { forme });
      }).schema,
    verifier: (r) => r.cables.length === 12,
  },
  {
    nom: "equipements-tres-proches",
    construire: () =>
      troisFormes("Des icônes qui se touchent ou se couvrent", (p, forme, x, rang) => {
        [[10, 0], [0, 12], [30, 25], [58, 8], [40, 60]].forEach(([dx, dy], k) => {
          const a = p.poser(`d_${rang}${k}a`, "switch", x, k * 200);
          const b = p.poser(`d_${rang}${k}b`, "serveur", x + dx, k * 200 + dy);
          p.cabler(a, b, { forme });
          if (k >= 2) p.cabler(b, a, { forme });
          if (k === 4) p.cabler(a, b, { forme });
        });
      }).schema,
    verifier: (r) => r.cables.length === 27,
  },
  {
    // Des milieux à la demie, négatifs : Math.round(−100,5) vaut −100.
    nom: "coordonnees-negatives",
    construire() {
      const p = new Plan("Loin à gauche et en haut", { cablesCoudes: true });
      p.poser("d_a", "switch", -800, -601);
      p.poser("d_b", "serveur", -501, -400);
      p.poser("d_c", "switch", -200, -40);
      p.poser("d_d", "routeur", 99, -20);
      p.poser("d_e", "pc", -501, 201);
      p.cabler("d_a", "d_b");
      p.cabler("d_c", "d_d");
      p.cabler("d_b", "d_e", { forme: "courbe" });
      p.cabler("d_e", "d_c", { forme: "droite" });
      p.cabler("d_e", "d_a");
      return p.schema;
    },
    verifier: (r) => r.cables[0].trace.some(([, y]) => y === -500) && r.cables[1].trace.some(([x]) => x === -50),
  },
  {
    nom: "coordonnees-decimales",
    construire: () =>
      troisFormes("Positions au millionième", (p, forme, x, rang) => {
        const a = p.poser(`d_${rang}a`, "switch", x + 0.1, 0.2);
        const b = p.poser(`d_${rang}b`, "serveur", x + 133.333333, 177.777778);
        const c = p.poser(`d_${rang}c`, "routeur", x - 66.666667, 210.123456);
        p.cabler(a, b, { forme });
        p.cabler(a, b, { forme });
        p.cabler(c, a, { forme });
        p.cabler(b, c, { forme, ...(forme === "coudee" ? {} : { points: [{ x: x + 40.000001, y: 260.5 }] }) });
        // Juste à gauche de zéro : kyfRev écrit « -0.0 ».
        p.cabler(p.poser(`d_${rang}d`, "switch", -0.04, 400 + rang * 150), p.poser(`d_${rang}e`, "pc", 200, 470 + rang * 150), { forme });
      }).schema,
    verifier: (r) => r.cables.length === 15 && r.cables.some((c) => c.chemins?.[0].startsWith("M-0.0 ")),
  },
  {
    nom: "formes-propres",
    construire() {
      const p = new Plan("Un tracé propre à certains câbles", { cablesCourbes: true, cablesCoudes: true });
      p.poser("d_a", "switch", 0, 0);
      p.poser("d_b", "serveur", 220, 200);
      p.poser("d_c", "pc", -220, 200);
      p.cabler("d_a", "d_b");
      p.cabler("d_a", "d_b", { forme: "coudee" });
      p.cabler("d_a", "d_b", { forme: "droite" });
      p.cabler("d_a", "d_c", { forme: "coudee" });
      p.cabler("d_c", "d_b", { forme: "droite" });
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => (c.coude ? "c" : c.courbe ? "o" : "d")).join("") === "ocdcd",
  },
  {
    nom: "supports",
    construire() {
      const p = new Plan("Tous les supports, et les traits choisis à la main");
      const supports = ["cuivre", "fibre-monomode", "fibre-multimode", "dac", "aoc", "radio", "cellulaire", "fibre-channel", "usb", "console", "virtuel", "operateur", "haute-disponibilite", "personnalise"];
      const relier = (k, reste) => p.cabler(p.poser(`d_${k}a`, "switch", 0, k * 80), p.poser(`d_${k}b`, "serveur", 260, k * 80), reste);
      supports.forEach((support, k) => relier(k, { support }));
      relier(14, { support: "fibre-multimode", trait: "points" });
      relier(15, { support: "cuivre", trait: "tirets", couleur: "#c0392b" });
      return p.schema;
    },
    verifier: (r) => new Set(r.cables.map((c) => c.support)).size === 14 && r.cables[14].tirets === "1 5" && r.cables[15].tirets === "8 5",
  },
  {
    // Les paires se tracent dans l'ordre de leur premier câble, pas dans celui des équipements ni des identifiants.
    nom: "ordre-des-paires",
    construire() {
      const p = new Plan("Un câble après l'autre", { cablesCoudes: true });
      for (const [id, x, y] of [["d_z", 0, 0], ["d_y", 80, 0], ["d_b", 380, 240], ["d_A", 300, 240]]) p.poser(id, "switch", x, y);
      p.cabler("d_z", "d_b");
      p.cabler("d_y", "d_A");
      p.cabler("d_b", "d_y");
      p.cabler("d_A", "d_z");
      p.cabler("d_z", "d_b");
      return p.schema;
    },
    verifier: (r) => new Set(r.cables.map((c) => JSON.stringify(c.route))).size >= 3,
  },
  {
    // Le premier équipement d'une paire est celui dont l'identifiant vient d'abord dans l'ordre des caractères : d_B
    // avant d_a. Entre deux L de même coût, c'est depuis lui que le câble part à la verticale.
    nom: "ordre-des-identifiants",
    construire() {
      const p = new Plan("Majuscules et minuscules", { cablesCoudes: true });
      for (const [k, [haut, bas]] of [["d_a", "d_B"], ["d_C", "d_c1"], ["d_f", "d_e"]].entries()) {
        p.poser(haut, "switch", k * 600, 0);
        p.poser(bas, "switch", k * 600 + 400, 300);
        p.poser(`d_obstacle${k}`, "switch-coeur", k * 600 + 200, 150);
        p.cabler(haut, bas);
        p.cabler(bas, haut);
      }
      return p.schema;
    },
    verifier: (r) => r.cables.map((c) => c.route.forme).join() === "l-horizontal,l-vertical,l-vertical,l-horizontal,l-horizontal,l-vertical",
  },
  { nom: "reseau-60", construire: () => reseau(60), verifier: (r) => r.schema.equipements.length === 60 && new Set(r.cables.map((c) => c.route?.forme)).size >= 4 },
  { nom: "reseau-60-peigne", construire: () => reseau(60, { cablesEnPeigne: true }), verifier: (r) => r.cables.filter((c) => c.route?.palier !== undefined).length > 20 },
  { nom: "reseau-200", construire: () => reseau(200), verifier: (r) => r.schema.equipements.length === 200 && new Set(r.cables.map((c) => c.route?.forme)).size >= 4 },
];
