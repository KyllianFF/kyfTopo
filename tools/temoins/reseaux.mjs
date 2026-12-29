// Deux réseaux inventés, plus grands : un seul choix de route différent en déplace d'autres derrière lui, et se voit.

import { hasard } from "./moteur.mjs";
import { Plan } from "./plan.mjs";

const RANGEES = [
  { part: 0.05, types: ["internet", "pare-feu"] },
  { part: 0.07, types: ["switch-coeur"] },
  { part: 0.18, types: ["switch", "switch-distribution"] },
  { part: 0.25, types: ["serveur", "nas", "hyperviseur"] },
  { part: 0.45, types: ["pc", "imprimante", "point-acces", "telephone-ip"] },
];

/** Un réseau de `nombre` équipements, par rangées un peu irrégulières ; toujours le même pour un même nombre. */
export function reseau(nombre, reglages = {}) {
  const suivant = hasard(`reseau-${nombre}`);
  const entier = (max) => Math.floor(suivant() * max);
  const choix = (liste) => liste[entier(liste.length)];
  const p = new Plan(`Réseau inventé de ${nombre} équipements`, { cablesCoudes: true, ...reglages });
  // Des identifiants de la forme de ceux de kyfRev, dans un ordre quelconque.
  const pris = new Set();
  const identifiant = () => {
    let id;
    do id = `d_${Array.from({ length: 6 }, () => "0123456789abcdefghijklmnopqrstuvwxyz"[entier(36)]).join("")}`;
    while (pris.has(id));
    pris.add(id);
    return id;
  };
  const rangees = [];
  let reste = nombre;
  let y = 0;
  for (const [rang, { part, types }] of RANGEES.entries()) {
    const total = rang === RANGEES.length - 1 ? reste : Math.max(2, Math.round(nombre * part));
    reste -= total;
    const rangee = [];
    // Au plus 25 de front ; un rang plein passe à la ligne.
    for (let k = 0; k < total; k++) {
      const [colonne, ligne] = [k % 25, Math.floor(k / 25)];
      const front = Math.min(25, total - ligne * 25);
      const x = Math.round((colonne - (front - 1) / 2) * (2400 / Math.max(front, 12))) + (entier(3) - 1) * 10;
      rangee.push(p.poser(identifiant(), choix(types), x, y + ligne * 150 + (entier(3) - 1) * 10, entier(12) === 0 ? choix(["petit", "grand"]) : undefined));
    }
    rangees.push(rangee);
    y += Math.ceil(total / 25) * 150 + 30;
  }
  const [arrivee, coeurs, acces, serveurs, postes] = rangees;
  const relier = (a, b) => {
    const de = [];
    const tirage = entier(40);
    if (tirage === 0) return p.cablerAgregat(a, b, 2 + entier(3), { support: "fibre-multimode" });
    if (tirage === 1) de.push({ palier: { axe: choix(["x", "y"]), position: entier(60) * 10 - 300 } });
    if (tirage === 2) de.push({ forme: "droite" });
    if (tirage === 3) de.push({ forme: "courbe" });
    const [x, z] = entier(3) === 0 ? [b, a] : [a, b];
    p.cabler(x, z, de[0]);
    if (tirage >= 37) p.cabler(z, x, de[0]);
    return undefined;
  };
  for (const a of arrivee) for (const c of coeurs.slice(0, 2)) relier(a, c);
  for (let k = 1; k < coeurs.length; k++) relier(coeurs[k - 1], coeurs[k]);
  for (const [k, s] of acces.entries()) {
    relier(coeurs[k % coeurs.length], s);
    if (entier(2) === 0) relier(s, coeurs[(k + 1) % coeurs.length]);
  }
  for (const s of serveurs) relier(choix(entier(4) === 0 ? coeurs : acces), s);
  for (const [k, poste] of postes.entries()) relier(acces[Math.floor((k * acces.length) / postes.length)], poste);
  return p.schema;
}
