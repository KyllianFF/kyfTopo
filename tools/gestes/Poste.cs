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

        static uint programme, voisin;
        static readonly List<Entree> tenus = new();

        /// <summary>Le seul programme qui peut recevoir un clic ou une touche.</summary>
        public static void Viser(int pid) => (programme, voisin) = ((uint)pid, 0);

        /// <summary>Notre seconde fenêtre, pour Alt+Tab : le clavier peut aussi y aller, pas la souris.</summary>
        public static void AccepterVoisin(int pid) => voisin = (uint)pid;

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

        /// <summary>La fenêtre visible de ce programme dont le titre contient ce mot, ou zéro.</summary>
        public static IntPtr Fenetre(int pid, string titre) =>
            Chercher(pid, fenetre => Titre(fenetre).Contains(titre, StringComparison.Ordinal));

        /// <summary>La boîte de Windows que ce programme a ouverte, « Ouvrir » ou « Enregistrer sous », ou zéro. Son titre suit la langue de Windows.</summary>
        public static IntPtr Boite(int pid) => Chercher(pid, fenetre => Classe(fenetre) == "#32770");

        /// <summary>Tout ce que ce programme montre : chaque fenêtre, sa classe et son titre.</summary>
        public static string[] Fenetres(int pid) => Visibles(fenetre => Proprietaire(fenetre) == (uint)pid).ConvertAll(Decrire).ToArray();

        /// <summary>Les fenêtres de l'explorateur de fichiers dont le titre contient ce mot.</summary>
        public static IntPtr[] Explorateurs(string titre) =>
            Visibles(fenetre => Classe(fenetre) == "CabinetWClass" && Titre(fenetre).Contains(titre, StringComparison.Ordinal)).ToArray();

        /// <summary>Demande à cette fenêtre de l'explorateur de se fermer. Aucune autre : le mot est celui d'un dossier à nous.</summary>
        public static void FermerExplorateur(IntPtr fenetre, string titre)
        {
            if (titre.Length == 0 || Array.IndexOf(Explorateurs(titre), fenetre) < 0)
                throw new InvalidOperationException($"{Decrire(fenetre)} n'est pas une fenêtre à fermer.");
            Exiger(PostMessageW(fenetre, 0x10, IntPtr.Zero, IntPtr.Zero), "WM_CLOSE");
        }

        static IntPtr Chercher(int pid, Predicate<IntPtr> voulue) =>
            Visibles(fenetre => Proprietaire(fenetre) == (uint)pid && voulue(fenetre)).Find(_ => true);

        /// <summary>De la fenêtre de devant à celle du fond.</summary>
        static List<IntPtr> Visibles(Predicate<IntPtr> voulue)
        {
            var trouvees = new List<IntPtr>();
            EnumWindows((fenetre, _) =>
            {
                if (IsWindowVisible(fenetre) && voulue(fenetre)) trouvees.Add(fenetre);
                return true;
            }, IntPtr.Zero);
            return trouvees;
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

        /// <summary>Vrai si la fenêtre est réduite dans la barre des tâches.</summary>
        public static bool Reduite(IntPtr fenetre) => IsIconic(fenetre);

        /// <summary>Le milieu de la croix de la fenêtre. Windows confirme que c'est elle.</summary>
        public static int[] Croix(IntPtr fenetre) => BoutonDeTitre(fenetre, 5, 20);

        /// <summary>Le milieu du bouton « Réduire ». Windows confirme que c'est lui.</summary>
        public static int[] Reduction(IntPtr fenetre) => BoutonDeTitre(fenetre, 1, 8);

        /// <summary>Un des trois boutons de la barre de titre : sa place en sixièmes, et le nom que Windows lui donne.</summary>
        static int[] BoutonDeTitre(IntPtr fenetre, int sixieme, int attendu)
        {
            Exiger(GetWindowRect(fenetre, out var place), "GetWindowRect");
            var boutons = new Rectangle();
            var refus = DwmGetWindowAttribute(fenetre, 5, ref boutons, Marshal.SizeOf<Rectangle>());
            if (refus != 0) throw new InvalidOperationException($"DWMWA_CAPTION_BUTTON_BOUNDS : 0x{refus:X8}");
            int x = place.Gauche + boutons.Gauche + (boutons.Droite - boutons.Gauche) * sixieme / 6;
            int y = place.Haut + (boutons.Haut + boutons.Bas) / 2;
            var ici = Sous(fenetre, x, y);
            if (ici != attendu) throw new InvalidOperationException($"Le bouton de titre n'est pas en {x}, {y} : Windows y voit {ici}, {attendu} attendu.");
            return new[] { x, y };
        }

        /// <summary>Ce que la fenêtre dit avoir en ce point : 2 pour la barre de titre, 8 pour « Réduire », 20 pour la croix.</summary>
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

        /// <summary>Le bouton gauche, ou le droit. Il ne s'enfonce que sur notre programme.</summary>
        public static void Bouton(bool enfonce, bool droit = false)
        {
            if (enfonce)
            {
                Exiger(GetCursorPos(out var ici), "GetCursorPos");
                var dessous = WindowFromPoint(ici);
                if (Proprietaire(dessous) != programme)
                    throw new InvalidOperationException($"Sous le pointeur, il y a {Decrire(dessous)}, pas kyfTopo.");
            }
            var clic = new Entree { Type = 0 };
            uint bas = droit ? 0x8u : 0x2u;
            clic.Quoi.Souris.Drapeaux = enfonce ? bas : bas * 2;
            Tenir(clic, enfonce, tenu => tenu.Type == 0 && tenu.Quoi.Souris.Drapeaux == bas);
        }

        /// <summary>Vrai si le pointeur a la forme d'une croix : kyfTopo la montre là où un câble se prend.</summary>
        public static bool PointeurEnCroix()
        {
            var pointeur = new Pointeur { Taille = (uint)Marshal.SizeOf<Pointeur>() };
            Exiger(GetCursorInfo(ref pointeur), "GetCursorInfo");
            return pointeur.Forme == LoadCursorW(IntPtr.Zero, new IntPtr(32515));
        }

        // --- Le clavier ---

        /// <summary>Une touche, par sa place sur le clavier : le signe qu'elle donne dépend de la disposition.</summary>
        public static void Touche(int place, bool etendue, bool enfoncee)
        {
            var devant = Proprietaire(GetForegroundWindow());
            if (enfoncee && devant != programme && (voisin == 0 || devant != voisin))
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
                if (tenu.Type == 0) Bouton(false, tenu.Quoi.Souris.Drapeaux == 0x8);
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

        // --- Le presse-papiers ---

        /// <summary>Remplace tout le presse-papiers : « texte », « image » ou « vide ». Rend le nombre de formats qu'il a ensuite.</summary>
        public static int Copier(string quoi)
        {
            // Windows veut une fenêtre à nous pour y écrire. Elle disparaît aussitôt : personne n'attend de réponse d'elle.
            var fenetre = CreateWindowExW(0, "STATIC", "", 0, 0, 0, 0, 0, new IntPtr(-3), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
            Exiger(fenetre != IntPtr.Zero, "CreateWindowEx");
            try
            {
                Ouvrir(fenetre);
                try
                {
                    Exiger(EmptyClipboard(), "EmptyClipboard");
                    if (quoi == "texte") Deposer(13, Encoding.Unicode.GetBytes("un texte venu d'ailleurs\0"));
                    if (quoi == "image") Deposer(8, Image());
                }
                finally { CloseClipboard(); }
            }
            finally { DestroyWindow(fenetre); }
            return CountClipboardFormats();
        }

        /// <summary>Le texte du presse-papiers, ou rien.</summary>
        public static string TexteCopie()
        {
            Ouvrir(IntPtr.Zero);
            try
            {
                var bloc = GetClipboardData(13);
                if (bloc == IntPtr.Zero) return "";
                var texte = GlobalLock(bloc);
                try { return Marshal.PtrToStringUni(texte) ?? ""; }
                finally { GlobalUnlock(bloc); }
            }
            finally { CloseClipboard(); }
        }

        /// <summary>Un autre programme peut le tenir un instant.</summary>
        static void Ouvrir(IntPtr fenetre)
        {
            for (var essai = 0; !OpenClipboard(fenetre); essai++)
            {
                if (essai == 20) throw new Win32Exception(Marshal.GetLastWin32Error(), "OpenClipboard");
                Thread.Sleep(50);
            }
        }

        static void Deposer(uint format, byte[] contenu)
        {
            var bloc = GlobalAlloc(2, new UIntPtr((uint)contenu.Length));
            Exiger(bloc != IntPtr.Zero, "GlobalAlloc");
            Marshal.Copy(contenu, 0, GlobalLock(bloc), contenu.Length);
            GlobalUnlock(bloc);
            // Une fois accepté, le bloc est à Windows.
            Exiger(SetClipboardData(format, bloc) != IntPtr.Zero, "SetClipboardData");
        }

        /// <summary>Une image grise de 4 sur 4, en 32 bits, comme la copie un logiciel de dessin.</summary>
        static byte[] Image()
        {
            var image = new byte[40 + 64];
            Array.Fill(image, (byte)0x80, 40, 64);
            foreach (var (place, valeur) in new[] { (0, 40), (4, 4), (8, 4), (12, 1), (14, 32), (20, 64) }) image[place] = (byte)valeur;
            return image;
        }

        // --- L'arbre d'accessibilité ---

        // Les nœuds lus ainsi n'ont pas de poignée vers la fenêtre : on n'en lit que `Cached`. Tout autre appel sur eux échoue.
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
            // Hors de la demande : c'est de la fenêtre que part la recherche, il lui faut sa poignée.
            var racine = AutomationElement.FromHandle(fenetre) ?? throw new InvalidOperationException("La fenêtre n'a pas d'arbre.");
            using (demande.Activate())
            {
                var noeuds = new List<Noeud>();
                foreach (AutomationElement element in racine.FindAll(TreeScope.Descendants, Condition.TrueCondition))
                {
                    try { noeuds.Add(Lire(element)); }
                    // Disparu pendant la lecture.
                    catch (ElementNotAvailableException) { }
                }
                return noeuds.ToArray();
            }
        }

        /// <summary>Le nœud que Windows trouve en ce point de l'écran, comme pour un doigt ou un lecteur d'écran.</summary>
        public static Noeud AuPoint(double x, double y)
        {
            using (demande.Activate())
                return Lire(AutomationElement.FromPoint(new System.Windows.Point(x, y))
                    ?? throw new InvalidOperationException($"Windows ne trouve rien en {x}, {y}."));
        }

        static Noeud Lire(AutomationElement element)
        {
            var lu = element.Cached;
            var place = lu.BoundingRectangle;
            var vide = place.IsEmpty;
            return new Noeud
            {
                Nom = lu.Name ?? "",
                Genre = (lu.ControlType?.ProgrammaticName ?? "inconnu").Replace("ControlType.", ""),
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

        /// <summary>Le jeton de ce programme : kyfTopo « complet », lancé en tant qu'administrateur, n'écoute aucun autre lancement.</summary>
        public static string Jeton(int pid)
        {
            using var lance = Process.GetProcessById(pid);
            Exiger(OpenProcessToken(lance.Handle, 8, out var jeton), "OpenProcessToken");
            try
            {
                Exiger(GetTokenInformation(jeton, 18, out var genre, 4, out _), "TokenElevationType");
                Exiger(GetTokenInformation(jeton, 20, out var eleve, 4, out _), "TokenElevation");
                var nom = genre switch { 1 => "ordinaire", 2 => "complet, en tant qu'administrateur", 3 => "limité", _ => "inconnu" };
                return $"{genre} ({nom}), élevé : {eleve}, séance {lance.SessionId}";
            }
            finally { CloseHandle(jeton); }
        }

        public static string Titre(IntPtr fenetre)
        {
            var texte = new StringBuilder(256);
            GetWindowTextW(fenetre, texte, texte.Capacity);
            return texte.ToString();
        }

        static string Classe(IntPtr fenetre)
        {
            var texte = new StringBuilder(256);
            GetClassNameW(fenetre, texte, texte.Capacity);
            return texte.ToString();
        }

        /// <summary>Le programme de cette fenêtre, sa classe et son titre.</summary>
        public static string Decrire(IntPtr fenetre)
        {
            if (fenetre == IntPtr.Zero) return "aucune fenêtre";
            string nom;
            try { nom = Process.GetProcessById((int)Proprietaire(fenetre)).ProcessName; }
            catch (ArgumentException) { nom = "programme fini"; }
            return $"{nom} (classe « {Classe(fenetre)} », titre « {Titre(fenetre)} »)";
        }

        delegate bool Visite(IntPtr fenetre, IntPtr rien);

        [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
        [StructLayout(LayoutKind.Sequential)] struct Rectangle { public int Gauche, Haut, Droite, Bas; }
        [StructLayout(LayoutKind.Sequential)] struct Pointeur { public uint Taille, Drapeaux; public IntPtr Forme; public Point Place; }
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

        [DllImport("advapi32", SetLastError = true)] static extern bool OpenProcessToken(IntPtr programme, uint droits, out IntPtr jeton);
        [DllImport("advapi32", SetLastError = true)]
        static extern bool GetTokenInformation(IntPtr jeton, int quoi, out uint valeur, uint taille, out uint rendue);
        [DllImport("kernel32")] static extern bool CloseHandle(IntPtr poignee);
        [DllImport("user32", SetLastError = true)] static extern uint SendInput(uint nombre, Entree[] entrees, int taille);
        [DllImport("user32", SetLastError = true)] static extern bool GetCursorPos(out Point point);
        [DllImport("user32")] static extern IntPtr WindowFromPoint(Point point);
        [DllImport("user32", SetLastError = true)] static extern bool GetCursorInfo(ref Pointeur pointeur);
        [DllImport("user32")] static extern IntPtr LoadCursorW(IntPtr module, IntPtr nom);
        [DllImport("user32", SetLastError = true)] static extern bool OpenClipboard(IntPtr fenetre);
        [DllImport("user32")] static extern bool CloseClipboard();
        [DllImport("user32", SetLastError = true)] static extern bool EmptyClipboard();
        [DllImport("user32")] static extern int CountClipboardFormats();
        [DllImport("user32")] static extern IntPtr GetClipboardData(uint format);
        [DllImport("user32", SetLastError = true)] static extern IntPtr SetClipboardData(uint format, IntPtr bloc);
        [DllImport("kernel32", SetLastError = true)] static extern IntPtr GlobalAlloc(uint drapeaux, UIntPtr taille);
        [DllImport("kernel32")] static extern IntPtr GlobalLock(IntPtr bloc);
        [DllImport("kernel32")] static extern bool GlobalUnlock(IntPtr bloc);
        [DllImport("user32")] static extern bool DestroyWindow(IntPtr fenetre);
        [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
        static extern IntPtr CreateWindowExW(uint plus, string classe, string titre, uint style, int x, int y, int largeur, int hauteur,
            IntPtr parent, IntPtr menu, IntPtr module, IntPtr rien);
        [DllImport("user32", SetLastError = true)] static extern bool SetProcessDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern IntPtr GetThreadDpiAwarenessContext();
        [DllImport("user32")] static extern int GetAwarenessFromDpiAwarenessContext(IntPtr contexte);
        [DllImport("user32")] static extern uint GetDpiForWindow(IntPtr fenetre);
        [DllImport("user32")] static extern int GetSystemMetrics(int quoi);
        [DllImport("user32", SetLastError = true)] static extern bool SystemParametersInfoW(uint quoi, uint a, ref Rectangle b, uint c);
        [DllImport("user32")] static extern bool EnumWindows(Visite visite, IntPtr rien);
        [DllImport("user32")] static extern bool IsWindowVisible(IntPtr fenetre);
        [DllImport("user32")] static extern bool IsIconic(IntPtr fenetre);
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
