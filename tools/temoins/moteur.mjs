// Charge le moteur TypeScript de kyfRev tel quel. Node lit le TypeScript, mais kyfRev importe ses modules sans
// extension (« ./modele ») : ce crochet essaie alors « .ts ». Rien n'est écrit dans le dossier de kyfRev.

import { existsSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

registerHooks({
  resolve(demande, contexte, suite) {
    if (demande.startsWith(".") && contexte.parentURL && !/\.[a-z]+$/i.test(demande)) {
      const url = new URL(`${demande}.ts`, contexte.parentURL);
      if (existsSync(fileURLToPath(url))) return suite(url.href, contexte);
    }
    return suite(demande, contexte);
  },
});

/** Les modules du moteur dont les témoins ont besoin, réunis. */
export async function chargerMoteur(dossier) {
  const module = (nom) => import(pathToFileURL(join(dossier, `${nom}.ts`)).href);
  const [dessin, format, modeles, vues] = await Promise.all(["dessin", "format", "modelesDeSchema", "vues"].map(module));
  return { ...dessin, ...format, ...modeles, ...vues };
}

/** Une suite de nombres entre 0 et 1, toujours la même pour une même graine (mulberry32). */
export function hasard(graine) {
  let etat = 0;
  for (const c of graine) etat = (Math.imul(etat, 31) + c.charCodeAt(0)) >>> 0;
  return () => {
    etat = (etat + 0x6d2b79f5) >>> 0;
    let t = etat;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * Exécute `construire` en rendant prévisibles les identifiants que kyfRev tire au sort : ils gardent leur vraie
 * forme (« d_k3x9… ») et leur ordre quelconque, mais sont les mêmes à chaque passage.
 */
export function avecIdentifiantsFixes(graine, construire) {
  const vrai = crypto.getRandomValues;
  const suivant = hasard(graine);
  crypto.getRandomValues = (octets) => {
    for (let i = 0; i < octets.length; i++) octets[i] = Math.floor(suivant() * 252);
    return octets;
  };
  try {
    return construire();
  } finally {
    crypto.getRandomValues = vrai;
  }
}
