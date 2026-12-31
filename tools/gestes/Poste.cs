// La vraie souris, le vrai clavier et l'arbre d'accessibilité, pour gestes.ps1. Seulement sur la machine Windows de GitHub.

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;

namespace KyfTopo.Gestes
{
    /// <summary>Un nœud de l'arbre d'accessibilité. Sa place est en pixels de l'écran.</summary>
    public sealed class Noeud
    {
        public string Nom { get; set; } = "";
        public string Genre { get; set; } = "";
        public string Valeur { get; set; } = "";
        public double X { get; set; }
        public double Y { get; set; }
        public double L { get; set; }
        public double H { get; set; }
        public bool Actif { get; set; }
        public bool Clavier { get; set; }
    }

    public static class Poste
    {
        /// <summary>Vrai seulement sur une machine de GitHub, dans notre workflow.</summary>
        static bool Permis =>
            Environment.GetEnvironmentVariable("GITHUB_ACTIONS") == "true"
            && Environment.GetEnvironmentVariable("KYFTOPO_GESTES") == "1";

        // Le script refuse déjà avant de charger ce fichier. Chargé autrement, il refuse aussi.
        static Poste()
        {
            if (!Permis) throw new InvalidOperationException("gestes : refusé. Il prend la souris et le clavier.");
            demande = Demander();
        }

        static uint programme;
        static readonly List<Entree> tenus = new();

        /// <summary>Le seul programme qui peut recevoir un clic ou une touche.</summary>
        public static void Viser(int pid) => programme = (uint)pid;

        // --- L'écran et la fenêtre ---

        /// <summary>Déclare le processus et ce fil conscients du DPI, et dit ce que Windows en retient.</summary>
        public static string DeclarerDpi()
        {
            var moniteur = new IntPtr(-4);
            var processus = SetProcessDpiAwarenessContext(moniteur);
            var erreur = Marshal.GetLastWin32Error();
            SetThreadDpiAwarenessContext(moniteur);
            var fil = GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext());
            if (fil != 2) throw new InvalidOperationException($"DPI : ce fil est au niveau {fil}, 2 attendu.");
            return processus ? "processus et fil par écran" : $"fil par écran ; processus déjà réglé (erreur {erreur})";
        }

        public static uint Dpi(IntPtr fenetre) => GetDpiForWindow(fenetre);

        public static int[] Ecran() => new[] { GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79) };

        /// <summary>La fenêtre visible du programme, ou zéro.</summary>
        public static IntPtr Fenetre(string titre)
        {
            var trouvee = IntPtr.Zero;
            EnumWindows((fenetre, _) =>
            {
                if (Proprietaire(fenetre) != programme || !IsWindowVisible(fenetre) || Titre(fenetre) != titre) return true;
                trouvee = fenetre;
                return false;
            }, IntPtr.Zero);
            return trouvee;
        }

        /// <summary>Met la fenêtre dans la place libre de l'écran. Rend sa place : gauche, haut, largeur, hauteur.</summary>
        public static int[] Placer(IntPtr fenetre, int largeur, int hauteur)
        {
            var libre = new Rectangle();
            Exiger(SystemParametersInfoW(0x30, 0, ref libre, 0), "SPI_GETWORKAREA");
            largeur = Math.Min(largeur, libre.Droite - libre.Gauche);
            hauteur = Math.Min(hauteur, libre.Bas - libre.Haut);
            Exiger(SetWindowPos(fenetre, IntPtr.Zero, libre.Gauche, libre.Haut, largeur, hauteur, 0x40), "SetWindowPos");
            Exiger(GetWindowRect(fenetre, out var place), "GetWindowRect");
            return new[] { place.Gauche, place.Haut, place.Droite - place.Gauche, place.Bas - place.Haut };
        }

        public static bool EstDevant(IntPtr fenetre) => GetForegroundWindow() == fenetre;

        /// <summary>Met la fenêtre devant ; si Windows refuse, clique sa barre de titre, comme on le ferait.</summary>
        public static void MettreDevant(IntPtr fenetre)
        {
            SetForegroundWindow(fenetre);
            Thread.Sleep(200);
            if (EstDevant(fenetre)) return;
            Exiger(GetWindowRect(fenetre, out var place), "GetWindowRect");
            int x = place.Gauche + 260, y = place.Haut + 14;
            if (Sous(fenetre, x, y) != 2) throw new InvalidOperationException("La barre de titre n'est pas où on l'attend.");
            Aller(x, y);
            Bouton(true);
            Bouton(false);
            Thread.Sleep(200);
        }

        /// <summary>La fenêtre de devant : son programme, sa classe et son titre.</summary>
        public static string Devant() => Decrire(GetForegroundWindow());

        /// <summary>Le milieu de la croix de la fenêtre. Windows confirme que c'est elle.</summary>
        public static int[] Croix(IntPtr fenetre)
        {
            Exiger(GetWindowRect(fenetre, out var place), "GetWindowRect");
            var boutons = new Rectangle();
            var refus = DwmGetWindowAttribute(fenetre, 5, ref boutons, Marshal.SizeOf<Rectangle>());
            if (refus != 0) throw new InvalidOperationException($"DWMWA_CAPTION_BUTTON_BOUNDS : 0x{refus:X8}");
            int x = place.Gauche + boutons.Droite - (boutons.Droite - boutons.Gauche) / 6;
            int y = place.Haut + (boutons.Haut + boutons.Bas) / 2;
            var ici = Sous(fenetre, x, y);
            if (ici != 20) throw new InvalidOperationException($"La croix n'est pas en {x}, {y} : Windows y voit {ici}, 20 attendu.");
            return new[] { x, y };
        }

        /// <summary>Ce que la fenêtre dit avoir en ce point : 2 pour la barre de titre, 20 pour la croix.</summary>
        static long Sous(IntPtr fenetre, int x, int y)
        {
            var point = new IntPtr((y << 16) | (x & 0xFFFF));
            var parti = SendMessageTimeoutW(fenetre, 0x84, IntPtr.Zero, point, 2, 3000, out var ici);
            return parti == IntPtr.Zero ? -1 : ici.ToInt64();
        }

        // --- La souris ---

        /// <summary>Place le pointeur, en pixels de l'écran, et vérifie qu'il y est.</summary>
        public static void Aller(int x, int y)
        {
            var ecran = Ecran();
            var pas = new Entree { Type = 0 };
            pas.Quoi.Souris.X = Sur65536(x - ecran[0], ecran[2]);
            pas.Quoi.Souris.Y = Sur65536(y - ecran[1], ecran[3]);
            pas.Quoi.Souris.Drapeaux = 0x1 | 0x8000 | 0x4000;
            Envoyer(pas);
            Exiger(GetCursorPos(out var ici), "GetCursorPos");
            if (ici.X != x || ici.Y != y)
                throw new InvalidOperationException($"Le pointeur est en {ici.X}, {ici.Y} au lieu de {x}, {y}.");
        }

        /// <summary>SendInput compte la largeur de l'écran en 65 536 parts, et arrondit vers le bas.</summary>
        static int Sur65536(int place, int taille) => (int)((place * 65536L + taille - 1) / taille);

        /// <summary>Le bouton gauche. Il ne s'enfonce que sur notre programme.</summary>
        public static void Bouton(bool enfonce)
        {
            if (enfonce)
            {
                Exiger(GetCursorPos(out var ici), "GetCursorPos");
                var dessous = WindowFromPoint(ici);
                if (Proprietaire(dessous) != programme)
                    throw new InvalidOperationException($"Sous le pointeur, il y a {Decrire(dessous)}, pas kyfTopo.");
            }
            var clic = new Entree { Type = 0 };
            clic.Quoi.Souris.Drapeaux = enfonce ? 0x2u : 0x4u;
            Tenir(clic, enfonce, tenu => tenu.Type == 0);
        }

        // --- Le clavier ---

        /// <summary>Une touche, par sa place sur le clavier : le signe qu'elle donne dépend de la disposition.</summary>
        public static void Touche(int place, bool etendue, bool enfoncee)
        {
            if (enfoncee && Proprietaire(GetForegroundWindow()) != programme)
                throw new InvalidOperationException($"Le clavier irait à {Devant()}, pas à kyfTopo.");
            var touche = new Entree { Type = 1 };
            touche.Quoi.Clavier.Place = (ushort)place;
            touche.Quoi.Clavier.Drapeaux = 0x8u | (etendue ? 0x1u : 0u) | (enfoncee ? 0u : 0x2u);
            Tenir(touche, enfoncee, tenu => tenu.Type == 1 && tenu.Quoi.Clavier.Place == place
                && (tenu.Quoi.Clavier.Drapeaux & 1) == (etendue ? 1u : 0u));
        }

        static void Tenir(Entree entree, bool enfonce, Predicate<Entree> meme)
        {
            Envoyer(entree);
            tenus.RemoveAll(meme);
            if (enfonce) tenus.Add(entree);
        }

        /// <summary>Relâche tout ce qui est resté enfoncé.</summary>
        public static void ToutLacher()
        {
            foreach (var tenu in tenus.ToArray())
            {
                if (tenu.Type == 0) Bouton(false);
                else Touche(tenu.Quoi.Clavier.Place, (tenu.Quoi.Clavier.Drapeaux & 1) != 0, false);
            }
        }

        /// <summary>Donne cette disposition à la fenêtre, comme la barre de langue : « 0000040C » pour la française.</summary>
        public static void Disposer(IntPtr fenetre, string nom)
        {
            var disposition = LoadKeyboardLayoutW(nom, 0);
            Exiger(disposition != IntPtr.Zero, "LoadKeyboardLayout");
            Exiger(PostMessageW(fenetre, 0x50, IntPtr.Zero, disposition), "WM_INPUTLANGCHANGEREQUEST");
        }

        /// <summary>La disposition du fil de la fenêtre, telle que Windows la rend : 0x040C040C pour la française.</summary>
        public static string Disposition(IntPtr fenetre) =>
            $"0x{(uint)GetKeyboardLayout(GetWindowThreadProcessId(fenetre, out _)).ToInt64():X8}";

        /// <summary>La place de la touche qui donne ce signe dans la disposition de la fenêtre, et si Maj est tenue.</summary>
        public static int[] Signe(IntPtr fenetre, char signe)
        {
            var disposition = GetKeyboardLayout(GetWindowThreadProcessId(fenetre, out _));
            var touche = VkKeyScanExW(signe, disposition);
            int tenues = (touche >> 8) & 0xFF;
            if (touche == -1 || tenues > 1) throw new InvalidOperationException($"« {signe} » demande plus que Maj sur ce clavier.");
            return new[] { (int)MapVirtualKeyExW((uint)(touche & 0xFF), 0, disposition), tenues };
        }

        // --- L'arbre d'accessibilité ---

        static readonly CacheRequest demande;

        static CacheRequest Demander()
        {
            var demande = new CacheRequest { TreeFilter = Automation.RawViewCondition, AutomationElementMode = AutomationElementMode.None };
            foreach (var propriete in new[]
            {
                AutomationElement.NameProperty, AutomationElement.ControlTypeProperty, AutomationElement.BoundingRectangleProperty,
                AutomationElement.IsEnabledProperty, AutomationElement.HasKeyboardFocusProperty, ValuePattern.ValueProperty,
            })
                demande.Add(propriete);
            return demande;
        }

        /// <summary>Tous les nœuds de la fenêtre, lus d'un seul coup.</summary>
        public static Noeud[] Arbre(IntPtr fenetre)
        {
            using (demande.Activate())
            {
                var tous = AutomationElement.FromHandle(fenetre).FindAll(TreeScope.Descendants, Condition.TrueCondition);
                var noeuds = new Noeud[tous.Count];
                for (var rang = 0; rang < noeuds.Length; rang++) noeuds[rang] = Lire(tous[rang]);
                return noeuds;
            }
        }

        /// <summary>Le nœud que Windows trouve en ce point de l'écran, comme pour un doigt ou un lecteur d'écran.</summary>
        public static Noeud AuPoint(double x, double y)
        {
            using (demande.Activate())
                return Lire(AutomationElement.FromPoint(new System.Windows.Point(x, y)));
        }

        static Noeud Lire(AutomationElement element)
        {
            var lu = element.Cached;
            var place = lu.BoundingRectangle;
            var vide = place.IsEmpty;
            return new Noeud
            {
                Nom = lu.Name ?? "",
                Genre = lu.ControlType.ProgrammaticName.Replace("ControlType.", ""),
                Valeur = element.GetCachedPropertyValue(ValuePattern.ValueProperty) as string ?? "",
                X = vide ? 0 : place.X,
                Y = vide ? 0 : place.Y,
                L = vide ? 0 : place.Width,
                H = vide ? 0 : place.Height,
                Actif = lu.IsEnabled,
                Clavier = lu.HasKeyboardFocus,
            };
        }

        // --- Windows ---

        static void Envoyer(Entree entree)
        {
            if (SendInput(1, new[] { entree }, Marshal.SizeOf<Entree>()) != 1)
                throw new Win32Exception(Marshal.GetLastWin32Error(), "SendInput");
        }

        static void Exiger(bool reussi, string appel)
        {
            if (!reussi) throw new Win32Exception(Marshal.GetLastWin32Error(), appel);
        }

        static uint Proprietaire(IntPtr fenetre)
        {
            GetWindowThreadProcessId(fenetre, out var pid);
            return pid;
        }

        static string Titre(IntPtr fenetre)
        {
            var texte = new StringBuilder(256);
            GetWindowTextW(fenetre, texte, texte.Capacity);
            return texte.ToString();
        }

        static string Decrire(IntPtr fenetre)
        {
            if (fenetre == IntPtr.Zero) return "aucune fenêtre";
            var classe = new StringBuilder(256);
            GetClassNameW(fenetre, classe, classe.Capacity);
            string nom;
            try { nom = Process.GetProcessById((int)Proprietaire(fenetre)).ProcessName; }
            catch (ArgumentException) { nom = "programme fini"; }
            return $"{nom} (classe « {classe} », titre « {Titre(fenetre)} »)";
        }

        delegate bool Visite(IntPtr fenetre, IntPtr rien);

        [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
        [StructLayout(LayoutKind.Sequential)] struct Rectangle { public int Gauche, Haut, Droite, Bas; }
        [StructLayout(LayoutKind.Sequential)] struct Entree { public uint Type; public Union Quoi; }
        [StructLayout(LayoutKind.Explicit)]
        struct Union
        {
            [FieldOffset(0)] public Souris Souris;
            [FieldOffset(0)] public Clavier Clavier;
        }
        [StructLayout(LayoutKind.Sequential)]
        struct Souris { public int X, Y; public uint Donnee, Drapeaux, Heure; public IntPtr Plus; }
        [StructLayout(LayoutKind.Sequential)]
        struct Clavier { public ushort Touche, Place; public uint Drapeaux, Heure; public IntPtr Plus; }

        [DllImport("user32", SetLastError = true)] static extern uint SendInput(uint nombre, Entree[] entrees, int taille);
        [DllImport("user32", SetLastError = true)] static extern bool GetCursorPos(out Point point);
        [DllImport("user32")] static extern IntPtr WindowFromPoint(Point point);
        [DllImport("user32", SetLastError = true)] static extern bool SetProcessDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern IntPtr GetThreadDpiAwarenessContext();
        [DllImport("user32")] static extern int GetAwarenessFromDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern uint GetDpiForWindow(IntPtr fenetre);
        [DllImport("user32")] static extern int GetSystemMetrics(int quoi);
        [DllImport("user32", SetLastError = true)] static extern bool SystemParametersInfoW(uint quoi, uint a, ref Rectangle b, uint c);
        [DllImport("user32")] static extern bool EnumWindows(Visite visite, IntPtr rien);
        [DllImport("user32")] static extern bool IsWindowVisible(IntPtr fenetre);
        [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr fenetre, out uint pid);
        [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr fenetre, StringBuilder texte, int taille);
        [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr fenetre, StringBuilder texte, int taille);
        [DllImport("user32", SetLastError = true)] static extern bool GetWindowRect(IntPtr fenetre, out Rectangle place);
        [DllImport("user32", SetLastError = true)]
        static extern bool SetWindowPos(IntPtr fenetre, IntPtr apres, int x, int y, int largeur, int hauteur, uint drapeaux);
        [DllImport("user32")] static extern IntPtr GetForegroundWindow();
        [DllImport("user32")] static extern bool SetForegroundWindow(IntPtr fenetre);
        [DllImport("user32", SetLastError = true)] static extern bool PostMessageW(IntPtr fenetre, uint message, IntPtr a, IntPtr b);
        [DllImport("user32")]
        static extern IntPtr SendMessageTimeoutW(IntPtr fenetre, uint message, IntPtr a, IntPtr b, uint drapeaux, uint limite, out IntPtr rendu);
        [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr fenetre, uint quoi, ref Rectangle valeur, int taille);
        [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadKeyboardLayoutW(string nom, uint drapeaux);
        [DllImport("user32")] static extern IntPtr GetKeyboardLayout(uint fil);
        [DllImport("user32", CharSet = CharSet.Unicode)] static extern short VkKeyScanExW(char signe, IntPtr disposition);
        [DllImport("user32")] static extern uint MapVirtualKeyExW(uint touche, uint sens, IntPtr disposition);
    }
}
