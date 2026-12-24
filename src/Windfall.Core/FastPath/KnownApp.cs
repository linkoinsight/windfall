using Windfall.Core.Languages;

namespace Windfall.Core.FastPath;

/// <summary>A program from the Start menu: the name people see, and what Windows starts it by.</summary>
public sealed record KnownApp(string Name, string Id)
{
    private static readonly string[] Tails = [" app", " appen", " application", " applikationen", " program", " programmet", " programma", " programm", " aplikace", " aplikacja", " applicazione", " aplicación", " aplicativo"];

    // The folders everybody has, by the names people use for them.
    private static readonly (string Name, string Id, string[] Words)[] Folders =
    [
        ("Downloads", "shell:Downloads", ["downloads", "hamtade filer", "nedladdningar", "hamtningar", "nedlastinger", "lataukset", "telechargements", "descargas", "transferencias", "scaricati", "pobrane", "stazene soubory", "letoltesek", "загрузки", "завантаження"]),
        ("Documents", "shell:Personal", ["documents", "dokument", "dokumenter", "dokumente", "dokumentti", "asiakirjat", "documenten", "documentos", "documenti", "dokumenty", "dokumentumok", "documente", "документы", "документи", "εγγραφα"]),
        ("Pictures", "shell:My Pictures", ["pictures", "photos", "bilder", "foton", "billeder", "kuvat", "afbeeldingen", "images", "imagenes", "imagens", "immagini", "obrazy", "obrazky", "kepek", "изображения", "зображення"]),
        ("Music", "shell:My Music", ["music", "musik", "musikk", "musiikki", "muziek", "musique", "musica", "muzyka", "hudba", "музыка", "музика"]),
        ("Videos", "shell:My Video", ["videos", "videor", "videoer", "videot", "filmer", "wideo", "видео", "відео"]),
        ("Desktop", "shell:Desktop", ["desktop", "skrivbord", "skrivbordet", "skrivebord", "skrivebordet", "tyopoyta"]),
        ("Recycle Bin", "shell:RecycleBinFolder", ["recycle bin", "trash", "trash can", "papperskorgen", "papperskorg", "papirkurven", "papirkurv", "papierkorb", "den papierkorb", "roskakori", "prullenbak", "prullenmand", "corbeille", "la corbeille", "papelera", "papelera de reciclaje", "la papelera", "cestino", "il cestino", "reciclagem", "lixeira", "kosz", "kos", "корзину", "кошик"])
    ];

    private static readonly string[] FolderWords = ["folder", "mappen", "mapp", "mappe", "mappa", "ordner", "dossier", "carpeta", "pasta", "cartella", "map", "kansio", "slozka", "папку", "папка", "my", "mina", "mitt", "min", "the"];

    /// <summary>One of the user's own folders: "my downloads folder", "mappen hämtade filer".</summary>
    public static KnownApp? FindFolder(string? said)
    {
        var words = Letters.Words(said).Select(w => Letters.Fold(w.Text)).ToArray();
        var name = string.Join(' ', words.Where(w => !FolderWords.Contains(w)));
        if (name.Length == 0) return null;
        // "Open music" may be a program. "Open the music folder" is not.
        var saysFolder = words.Length > name.Count(c => c == ' ') + 1;
        var found = Folders.FirstOrDefault(f => f.Words.Contains(name));
        return found.Id is not null && (saysFolder || found.Name is "Downloads" or "Documents" or "Pictures" or "Recycle Bin") ? new KnownApp(found.Name, found.Id) : null;
    }

    /// <summary>The address Windows opens this by.</summary>
    public string Address => Id.StartsWith("shell:", StringComparison.Ordinal) ? Id : @"shell:AppsFolder\" + Id;

    /// <summary>The one program that fits what was said, or null when none does or several fit equally well.</summary>
    public static KnownApp? Find(string? said, IReadOnlyList<KnownApp>? apps)
    {
        if (apps is null || apps.Count == 0) return null;
        var name = Letters.Fold(Letters.Plain(said));
        foreach (var tail in Tails)
            if (name.EndsWith(Letters.Fold(tail), StringComparison.Ordinal)) name = name[..^tail.Length];
        if (name.Length < 2 || name.Count(c => c == ' ') > 4) return null;

        var all = apps.Select(a => (App: a, Name: Letters.Fold(Letters.Plain(a.Name)))).ToArray();
        return One(a => a == name) ??
               // "Kalkylator" is called "Kalkylatorn" in the menu, and "Excel" may be "Microsoft Excel".
               (name.Length >= 4 ? One(a => a.Replace(" ", "") == name.Replace(" ", "")) ?? One(a => a.Length - name.Length is > 0 and <= 2 && a.StartsWith(name, StringComparison.Ordinal)) : null) ??
               (name.Length >= 4 ? One(a => a.StartsWith(name + " ", StringComparison.Ordinal)) ?? One(a => a.EndsWith(" " + name, StringComparison.Ordinal)) : null) ??
               (name.Length >= 5 ? One(a => Letters.Distance(a, name, 2) <= (name.Length >= 9 ? 2 : 1)) : null);

        KnownApp? One(Func<string, bool> fits) => all.Where(a => fits(a.Name)).Select(a => a.App).DistinctBy(a => a.Id).Take(2).ToArray() is [var only] ? only : null;
    }
}
