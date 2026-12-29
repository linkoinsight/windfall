using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Models;

namespace Windfall.Core.Safety;

/// <summary>What the decision needs to know beyond the step itself: where the keyboard is, what a drop lands on, and what a dialog is asking.</summary>
/// <param name="FocusUnknown">It was looked for and the program did not say. Not the same as nobody having looked.</param>
/// <param name="NearbyUnknown">The question next to a plain "OK" could not be read in time.</param>
/// <param name="Around">What stands around a button that takes something away. It is not judged, only remembered: a program that asks "Are you sure?" afterwards asks about the same thing.</param>
/// <param name="IsEnterKnown">It is known what Enter does in the field, such as searching, so what the page is called says nothing more about it.</param>
public sealed record ActionContext(
    UiElementNode? Focused = null,
    UiElementNode? DropTarget = null,
    string? NearbyText = null,
    bool FocusUnknown = false,
    bool NearbyUnknown = false,
    bool IsEnterKnown = false,
    RunBoxText? RunBox = null,
    IReadOnlyList<string>? SelectedNames = null,
    int SelectedCount = 0,
    AlsoThere? AlsoThere = null,
    string? Around = null);

/// <summary>Another control at the place that is pressed, with the question that stands next to it.</summary>
public sealed record AlsoThere(UiElementNode Node, string? NearbyText = null, bool NearbyUnknown = false);

/// <summary>What is written in the box that Win+R opens.</summary>
/// <param name="Text">Null when it cannot be read.</param>
public sealed record RunBoxText(string? Text);

public sealed partial class RiskPolicyEngine
{
    private static readonly Regex DestructiveControlRegex = CreateDestructiveControlRegex();
    private static readonly Regex ElevatedControlRegex = CreateElevatedControlRegex();

    // Win+R is not here: it only opens a box, and what is written in the box is judged when it is about to start.
    private static readonly Dictionary<string, string> DangerousKeyCombos = new(StringComparer.OrdinalIgnoreCase)
    {
        ["shift+delete"] = "This deletes what is selected for good, without the Recycle Bin.",
        ["ctrl+alt+delete"] = "This leaves what you are doing and opens the screen where you can lock the computer or sign out.",
        ["win+l"] = "This locks the computer, and you have to sign in again.",
        ["win+x"] = "This opens a menu where a single key can turn the computer off."
    };

    private static readonly string[] ModifierOrder = ["ctrl", "alt", "shift", "win"];

    private static readonly HashSet<string> TerminalProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "windowsterminal", "wt", "cmd", "powershell", "powershell_ise", "pwsh", "conhost", "openconsole", "wezterm-gui", "alacritty", "mintty", "hyper", "tabby", "putty", "bash", "wsl"
    };

    private static readonly HashSet<string> SystemTools = new(StringComparer.OrdinalIgnoreCase)
    {
        "regedit", "regedt32", "reg", "diskpart", "mmc", "msconfig", "bcdedit", "taskschd", "schtasks", "gpedit", "secpol", "services", "diskmgmt", "compmgmt",
        "wscript", "cscript", "mshta", "rundll32", "regsvr32", "msiexec", "format", "shutdown", "vssadmin", "wmic", "cipher", "logoff", "tsdiscon",
        "systemreset", "rstrui", "runas", "pcalua", "forfiles", "certutil", "bitsadmin", "takeown", "icacls"
    };

    /// <summary>Programs that come with Windows and do nothing by being opened. By their plain name they are started without a question; the rest are looked up among the installed ones.</summary>
    private static readonly HashSet<string> EverydayPrograms = new(StringComparer.OrdinalIgnoreCase)
    {
        "explorer", "notepad", "calc", "mspaint", "write", "winver", "snippingtool", "charmap", "osk", "magnify", "narrator", "control", "taskmgr", "dxdiag", "msinfo32", "sndvol", "mstsc"
    };

    private static readonly HashSet<string> ChatProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "slack", "teams", "ms-teams", "discord", "whatsapp", "whatsapp.root", "telegram", "signal", "messenger", "skype", "zoom", "viber", "element"
    };

    private static readonly HashSet<string> MailProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "outlook", "olk", "hxoutlook", "thunderbird", "mailspring", "em client", "mailclient"
    };

    // A prompt to an assistant is not a message to another person.
    private static readonly HashSet<string> AssistantProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "antigravity", "claude", "chatgpt", "codex", "cursor", "windsurf"
    };

    // The message box in a code editor belongs to an assistant as well. Its terminal is recognised separately.
    private static readonly HashSet<string> EditorProcesses = new(StringComparer.OrdinalIgnoreCase) { "code", "code - insiders", "vscodium" };

    // What is taken away in a document comes back with Ctrl+Z, and in the program's own boxes, such as "Find and Replace", there is only what one has written. "Save as" is one of
    // Windows' own, and there Delete takes away a file.
    private static bool IsDocument(WindowInfo? window) => window is not null && DocumentProcesses.Contains(window.ProcessName) && DocumentTitle().IsMatch(window.Title);

    // Where files, templates or names are kept there is nothing to take back either.
    private static bool IsWrittenInBox(WindowInfo? window, UiElementNode? focused) => window is { IsDialog: false, Title.Length: > 0 } && DocumentProcesses.Contains(window.ProcessName) && !Keeps().IsMatch(window.Title) &&
        focused is null or { ControlType: "Window" or "Pane" or "Group" or "Custom" or "Button" or "CheckBox" or "RadioButton" };

    [GeneratedRegex(@"open|save|template|organi|manage|gallery|building|recover|version|librar|macro|office|öppna|spara|mall|hanter|ordna|galleri|makro|öffnen|speicher|vorlage|verwalt|ouvrir|enregistrer|modèle|gérer|abrir|guardar|salvar|plantilla|modelo|administra|gerenci|apri|salva|modello|gesti|openen|opslaan|sjabloon|beheer", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Keeps();

    // In these one writes, and "Format" is about how it looks.
    private static bool IsWrittenIn(WindowInfo? window) => window is not null &&
        (DocumentProcesses.Contains(window.ProcessName) || EditorProcesses.Contains(window.ProcessName) || MailProcesses.Contains(window.ProcessName) || WritingProcesses.Contains(window.ProcessName));

    private static readonly HashSet<string> WritingProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "notepad", "wordpad", "onenote", "onenotem", "mspub", "visio", "notepad++", "sublime_text", "cursor", "windsurf", "devenv", "obsidian", "typora", "wps", "et", "wpp", "scribus", "gimp", "photoshop", "indesign",
        "illustrator", "acrobat", "acrord32", "foxitpdfeditor"
    };

    /// <summary>
    /// "OK" in a box where one sets something in a document, such as "Paragraph". Some programs are too slow to say what is written in theirs, but what is set there comes back with
    /// Ctrl+Z. A question has the program's own name over it, or a question mark, and what is about safety or taking away says so.
    /// </summary>
    private static bool IsSettingInDocument(WindowInfo? window, string label) => window is { Title: { Length: > 0 } title } && DocumentProcesses.Contains(window.ProcessName) && !window.IsDialog &&
        (Okays.Value.Contains(label.Trim(' ', '.')) || label.Equals("apply", StringComparison.OrdinalIgnoreCase)) && !title.TrimEnd().EndsWith('?') && !MoreThanLooks().IsMatch(title) &&
        RiskLexicon.WithoutLooks(RiskLexicon.Normalize(title)) is var about && RiskLexicon.MatchLabel(about, anywhereWhenLong: true) is null && !DestructiveControlRegex.IsMatch(about);

    private static readonly Lazy<HashSet<string>> Okays = new(() => new(QuestionWords.Languages.Select(l => QuestionWords.For(l).Yes.Ok), StringComparer.OrdinalIgnoreCase));

    [GeneratedRegex("office|microsoft|word|excel|powerpoint|paint|ma[ck]ro|securi|sécuri|seguri|sicurez|säkerhet|sicherheit|sikkerhed|sikkerhet|beveilig|trust|certifi|exten|password|lösenord|kennwort|warning|varning|error|confirm|bekräfta|mail|merge|kopplad|koppla dok|serie|print|skriv ut|udskriv|drucken|imprim|stamp|afdruk|share|dela|teilen|partag|compart|condivid|delen|send|post|online|connect|anslut", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex MoreThanLooks();

    // Beside the document, such as the queries of a workbook or recent files, there is nothing to take back. Microsoft's programs have such lists and say when the cursor is in one.
    private static bool IsBeside(UiElementNode? focused, string process) => focused is null
        ? process.Equals("excel", StringComparison.OrdinalIgnoreCase) || process.Equals("winword", StringComparison.OrdinalIgnoreCase) || process.Equals("powerpnt", StringComparison.OrdinalIgnoreCase)
        : focused.ControlType is "List" or "ListItem" or "Tree" or "TreeItem" or "TabItem";

    private static readonly HashSet<string> DocumentProcesses = new(StringComparer.OrdinalIgnoreCase) { "mspaint", "winword", "excel", "powerpnt", "soffice", "soffice.bin" };

    [GeneratedRegex(@"(-\s+(Paint|Word|Excel|PowerPoint)|LibreOffice (Writer|Calc|Impress|Draw))$", RegexOptions.CultureInvariant)]
    private static partial Regex DocumentTitle();

    private static readonly Regex MessageField = RiskLexicon.Words([
        "messages?", "compose", "reply", "comments?", "chat", "meddelande", "meddelanden", "svara", "svar", "kommentar", "kommentera", "chatt", "inlägg",
        "melding", "besked", "viesti", "nachricht", "antwort", "antworten", "répondre", "commentaire", "mensaje", "responder", "comentario", "messaggio", "rispondi",
        "commento", "bericht", "antwoord", "reactie", "mensagem", "comentário", "wiadomość", "odpowiedz", "komentarz", .. RiskyWords.Of("message")]);

    private static readonly Regex SearchField = RiskLexicon.Words([
        "search", "find", "filter", "address", "url", "sök", "hitta", "filtrera", "adress", "adressfält", "søg", "søk", "haku", "suche", "suchen", "rechercher",
        "buscar", "cerca", "zoeken", "pesquisar", "szukaj", .. RiskyWords.Of("search")]);

    private static readonly Regex Checkout = RiskLexicon.Words([
        "checkout", "payment", "pay", "billing", "kassa", "kassan", "betalning", "betala", "betaling", "kasse", "zahlung", "bezahlen", "paiement", "payer", "pago", "pagar",
        "pagamento", "cassa", "afrekenen", "płatność", "maksu", "order", "purchase", "buy", "köp", "köpet", "beställning", "bestilling", "bestellung", "commande", "pedido", "ordine",
        "bestelling", "zamówienie", "tilaus", "card number", "name on card", "cardholder", "kortnummer", "korthållare", "namn på kortet", .. RiskyWords.Of("checkout")]);

    internal static readonly Regex RecycleBin = RiskLexicon.Words(["recycle bin", "trash", "papperskorgen", "papirkurven?", "papierkorb", "corbeille", "papelera", "cestino", "prullenbak", "roskakori", "kosz", "lixeira", .. RiskyWords.Of("bin")]);

    // "example.com", "example.com:8080/page" or "localhost:3000", with nothing that could be a path or another kind of address.
    private static readonly Regex WebHost = new(
        @"^(?:localhost|[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+)(?::\d{1,5})?(?:[/?#][^\s\\]*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static readonly Regex FileName = new(@"\.\p{L}[\p{L}\p{N}]{0,9}$", RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static readonly HashSet<string> Titles = new(StringComparer.OrdinalIgnoreCase) { "ListItem", "DataItem", "Hyperlink", "Link" };

    private static readonly HashSet<string> TextControls = new(StringComparer.OrdinalIgnoreCase) { "Edit", "Document", "ComboBox", "Spinner" };

    /// <summary>Documents, Pictures, the Recycle Bin and the others that everybody has, by what Windows calls them. "shell:" with nothing but a name after it is always a folder, and it is only shown. What is put in Startup starts by itself from then on, so that one is asked about.</summary>
    public static bool IsOwnFolder(string? address) => address?.Trim() is { } name && name.StartsWith("shell:", StringComparison.OrdinalIgnoreCase) && WindowsFolder().IsMatch(name) &&
        !name.EndsWith("startup", StringComparison.OrdinalIgnoreCase);

    private static readonly string[] KnownBrowsers = ["chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "arc"];

    public static bool IsBrowser(string program) => KnownBrowsers.Contains(program.ToLowerInvariant());

    private static readonly HashSet<string> ProgramExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".msi", ".msp", ".msix", ".msixbundle", ".appx", ".appinstaller", ".bat", ".cmd", ".com", ".ps1", ".psm1", ".ps1xml", ".vbs", ".vbe", ".js", ".jse", ".ws", ".wsf",
        ".wsh", ".hta", ".scr", ".pif", ".reg", ".inf", ".lnk", ".jar", ".py", ".pyw", ".cpl", ".msc", ".url", ".dll", ".xll", ".chm", ".application",
        // Documents that can carry programs, and disk images that hide where their contents came from.
        ".docm", ".dotm", ".xlsm", ".xltm", ".xlam", ".pptm", ".ppsm", ".iso", ".img", ".vhd", ".vhdx"
    };

    // To read, look at or listen to.
    private static readonly HashSet<string> Shown = new(StringComparer.OrdinalIgnoreCase)
    {
        ".html", ".htm", ".pdf", ".txt", ".md", ".csv", ".rtf", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".epub",
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".tif", ".tiff", ".heic", ".mp4", ".webm", ".mov", ".mkv", ".avi", ".mp3", ".wav", ".m4a", ".ogg", ".flac"
    };

    /// <summary>Whether that is a file on this computer to read, look at or listen to, and not one that does something.</summary>
    public static bool IsToLookAt(string file) => Shown.Contains(ExtensionOf(file)) && File.Exists(file) && !IsOnNetworkDrive(file);

    // Windows takes a folder with an identity in its name for something else than a folder.
    private static bool IsFolder(string path) => !path.Contains('{') && Directory.Exists(path) && !IsOnNetworkDrive(path);

    /// <summary>
    /// What Explorer finds when it is asked to search in a folder on this computer: "search-ms:query=ext:.mp4&crumb=location:C:\Users". It shows a list and nothing more. One in a
    /// place that is not named, or on another computer, is something else.
    /// </summary>
    public static bool IsSearchHere(string? address)
    {
        const string search = "search-ms:";
        if (address?.Trim().Trim('"') is not { } asked || !asked.StartsWith(search, StringComparison.OrdinalIgnoreCase)) return false;
        // What stands for a sign can stand for the sign that stands for another.
        var plain = asked[search.Length..];
        for (var i = 0; i < 4 && Uri.UnescapeDataString(plain) is var next; i++) { if (next == plain) break; plain = next; }
        if (plain.Contains('%') || plain.Contains('"') || plain.Any(char.IsControl) || OtherComputer().IsMatch(plain) || plain.Contains("subquery", StringComparison.OrdinalIgnoreCase)) return false;
        var places = SearchedPlace().Matches(plain);
        return places.Count > 0 && places.Count == Location().Count(plain) && places.All(p => !IsOnNetworkDrive(p.Groups[1].Value));
    }

    [GeneratedRegex(@"location:\s*([a-z]:)(?=[\\/&]|$)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex SearchedPlace();

    [GeneratedRegex(@"[\\/]\s*[\\/]")]
    private static partial Regex OtherComputer();

    [GeneratedRegex("location", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Location();

    // A letter can stand for a folder on another computer.
    private static bool IsOnNetworkDrive(string file) => new DriveInfo(file[..1]).DriveType == DriveType.Network;

    private const string Payment = "Enter sends the form, and this looks like a payment page.", Access = "This lets somebody in to an account of yours, or tells them who you are.",
        UnknownProgram = "This starts a program Windfall does not know.",
        MailSends = "Alt+S sends the message in this mail program.", Sends = "Ctrl+Enter sends the message in most mail and chat programs.", EnterSends = "Enter sends the message.",
        NotUndone = "You may not be able to undo this.", MayBePassword = "This program does not say where the cursor is, so it could be in a password box.", AnswersAbout = "” answers a question about “";

    // To send or book something, a word is enough: it was asked for in so many words, and the question says what it is. For everything else that is asked about, somebody
    // has to be at the computer. It may run something, cost money or let somebody in, and a voice can come from anywhere.
    private static readonly HashSet<string> WordIsEnough = [MailSends, Sends, EnterSends, NotUndone, MayBePassword];

    private static bool TakesClick(RiskTier tier, string reason) =>
        tier >= RiskTier.Destructive || (tier == RiskTier.Elevated && !WordIsEnough.Contains(reason) && !reason.Contains(AnswersAbout, StringComparison.Ordinal));

    /// <summary>
    /// Whether it would be asked about only because Ctrl+Enter sends in many programs, where nothing says that a message is being written: in a drawing, a cell or a box of code.
    /// The button for it says what it does, and then there is a better question to ask, or none.
    /// </summary>
    public static bool IsBetterPressed(RiskDecision decision, WindowInfo? window, UiElementNode? focused) =>
        decision is { RequiresConfirmation: true, Reason: Sends } && window is { ProcessName: var process } &&
        !MailProcesses.Contains(process) && !ChatProcesses.Contains(process) && !MessageField.IsMatch(RiskLexicon.Normalize(focused?.Name));

    /// <summary>Whether it is asked about because something is taken away, and not for money, a command or anything else.</summary>
    public static bool IsAboutLosing(RiskDecision decision) => decision is { Tier: RiskTier.Destructive, HardBlocked: false, Command: null } &&
        (decision.Reason == RiskLexicon.Consequence("delete") || decision.Reason.StartsWith(DeleteRemoves, StringComparison.Ordinal) || decision.Reason == DangerousKeyCombos["shift+delete"] ||
         (decision.Reason.IndexOf(AnswersAbout, StringComparison.Ordinal) is >= 0 and var at && !RiskLexicon.MayCostMoney(decision.Reason[(at + AnswersAbout.Length)..].TrimEnd('.', '”'))));

    private const string DeleteRemoves = "Delete removes what";

    public RiskDecision Evaluate(
        ActionStep step,
        UiElementNode? targetElement,
        WindowInfo? targetWindow,
        SafetyMode mode,
        WindfallConfig config) => Evaluate(step, targetElement, targetWindow, mode, config, new ActionContext());

    public RiskDecision Evaluate(
        ActionStep step,
        UiElementNode? targetElement,
        WindowInfo? targetWindow,
        SafetyMode mode,
        WindfallConfig config,
        ActionContext context)
    {
        // Two controls lie at the place, and it is not certain which of them is in front. Then the more careful answer of the two counts.
        if (context.AlsoThere is { } also)
        {
            var seen = Evaluate(step, targetElement, targetWindow, mode, config, context with { AlsoThere = null });
            var told = Evaluate(step, also.Node, targetWindow, mode, config, context with { AlsoThere = null, NearbyText = also.NearbyText, NearbyUnknown = also.NearbyUnknown });
            static int Weight(RiskDecision d) => (d.HardBlocked ? 100 : d.RequiresConfirmation ? 20 : 0) + 2 * (int)d.Tier + (d.TakesClick ? 1 : 0);
            return Weight(told) > Weight(seen) ? told with { About = also.Node } : seen;
        }

        // 1. Read-only / wait steps are always safe.
        if (step.Kind is ActionKind.WaitMs or ActionKind.WaitUiChange)
        {
            return new RiskDecision(RiskTier.ReadOnly, true, false, false, "Non-mutating observation/wait step.");
        }

        // 2. Hard block: password / credential fields are NEVER touched regardless of safety mode.
        // Typing and keys land where the keyboard is, so that field counts as much as a named one.
        var secret = targetElement is not null && IsPasswordTarget(targetElement) ? targetElement
            : UsesKeyboard(step) && targetElement is null && context.Focused is not null && IsPasswordTarget(context.Focused) && !LeavesField(step) ? context.Focused
            : null;
        if (secret is not null)
        {
            return new RiskDecision(
                RiskTier.Forbidden,
                AllowedWithoutConfirm: false,
                HardBlocked: true,
                RequiresConfirmation: false,
                Reason: $"Hard-blocked: '{secret.Name}' is a password or secret field. Fill it in yourself.");
        }

        // 3. Hard block: privacy-excluded windows (password managers, credential dialogs). Going from one to something else neither reads nor touches it.
        if (targetWindow is not null && step.Kind is not (ActionKind.FocusWindow or ActionKind.OpenOrFocusApp or ActionKind.LaunchApp or ActionKind.OpenUrl) &&
            (targetWindow.IsPrivacyExcluded || ConfigLoader.IsWindowPrivacyExcluded(targetWindow.ProcessName, targetWindow.Title, config)))
        {
            return new RiskDecision(
                RiskTier.Forbidden,
                AllowedWithoutConfirm: false,
                HardBlocked: true,
                RequiresConfirmation: false,
                Reason: $"Hard-blocked: window '{targetWindow.Title}' ({targetWindow.ProcessName}) is protected by Privacy Shield.");
        }

        // Pointing at something changes nothing.
        if (step.Kind is ActionKind.HoverId or ActionKind.HoverXy)
            return new RiskDecision(RiskTier.ReadOnly, true, false, false, "Non-mutating observation/wait step.");

        // 4. Classify mutation risk tier.
        var command = StartsFromRunBox(step, targetElement, context);
        var (tier, reason) = command is not null ? ClassifyCommand(command) : ClassifyMutation(step, targetElement, targetWindow, config, context);

        // 5. Apply active SafetyMode policy.
        var decision = mode switch
        {
            SafetyMode.DryRun => new RiskDecision(
                tier,
                AllowedWithoutConfirm: false,
                HardBlocked: false,
                RequiresConfirmation: false,
                Reason: $"DryRun mode active ({tier}): {reason}"),

            SafetyMode.TieredLive => tier switch
            {
                RiskTier.ReadOnly or RiskTier.Benign =>
                    new RiskDecision(tier, AllowedWithoutConfirm: true, HardBlocked: false, RequiresConfirmation: false, Reason: reason),
                RiskTier.Elevated or RiskTier.Destructive =>
                    new RiskDecision(tier, AllowedWithoutConfirm: false, HardBlocked: false, RequiresConfirmation: true, Reason: reason),
                _ =>
                    new RiskDecision(RiskTier.Forbidden, false, true, false, reason)
            },

            SafetyMode.FullLive => tier switch
            {
                RiskTier.Destructive =>
                    new RiskDecision(tier, AllowedWithoutConfirm: false, HardBlocked: false, RequiresConfirmation: true, Reason: reason),
                RiskTier.Forbidden =>
                    new RiskDecision(RiskTier.Forbidden, false, true, false, reason),
                _ =>
                    new RiskDecision(tier, AllowedWithoutConfirm: true, HardBlocked: false, RequiresConfirmation: false, Reason: reason)
            },

            _ => new RiskDecision(RiskTier.Forbidden, false, true, false, "Unknown safety mode.")
        };
        return decision with { Command = command, TakesClick = TakesClick(tier, reason) };
    }

    /// <summary>
    /// What a step starts from the box that Win+R opens, or null when it starts nothing. Empty when there is something there that cannot be read.
    /// Text written there always takes the place of what is in the box.
    /// </summary>
    public static string? StartsFromRunBox(ActionStep step, UiElementNode? target, ActionContext context)
    {
        if (context.RunBox is not { } box) return null;
        // Cancel and Browse, as Windows numbers them in every language.
        static bool IsWayOut(UiElementNode? it) => it is { AutomationId: "2" or "12288" or "Close" };

        if (step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType)
        {
            // In this box every line break is Enter or the OK button, wherever in the text it stands.
            if (step.EffectiveText.IndexOfAny(['\n', '\r']) < 0) return null;
            return step.EffectiveText.Trim() is { Length: > 0 } typed ? typed : box.Text?.Trim() ?? string.Empty;
        }

        var starts = step.Kind switch
        {
            ActionKind.KeyCombo => NormalizeKeyCombo(step.Keys ?? string.Empty) is var keys &&
                !IsWayOut(context.Focused) && (PressesEnter(keys) || (PressesSpace(keys) && context.Focused is null or { ControlType: "Button" })),
            ActionKind.ClickId or ActionKind.InvokeOrClickId or ActionKind.ClickSemantic or ActionKind.ClickXy or ActionKind.DoubleClickId or ActionKind.DoubleClickXy =>
                target is not { ControlType: "Edit" or "ComboBox" or "Text" or "Window" or "TitleBar" } && !IsWayOut(target),
            _ => false
        };
        return starts ? box.Text ?? string.Empty : null;
    }

    // Holding Shift or Ctrl does not keep Enter or Space from pressing the button that has the keyboard. Alt+Space opens the window's menu, and Win+Space changes the language.
    private static bool PressesEnter(string combo) => combo == "enter" || combo.EndsWith("+enter", StringComparison.Ordinal);

    private static bool PressesSpace(string combo) => combo is "space" or "shift+space" or "ctrl+space" or "ctrl+shift+space";

    /// <summary>A folder, a page in Settings or a program by its plain name is only opened. Everything else is asked about, with the words of the command.</summary>
    private static (RiskTier Tier, string Reason) ClassifyCommand(string command)
    {
        const string unsure = "Cancel if you are not sure what it does.";
        var line = command.Trim();
        if (line.Length == 0) return (RiskTier.Elevated, "The command could not be read. " + unsure);
        if (CommandText.FindRisk(line) is { } risk) return (RiskTier.Destructive, risk);
        if (InnerPages.IsWindowsSettings(line) || (WindowsFolder().IsMatch(line) && !HasNamesakeAtHome("explorer"))) return (RiskTier.Benign, "Shows a page in Settings or a folder.");
        if (IsSearchHere(line) || (ControlPanel().IsMatch(line) && !HasNamesakeAtHome("control"))) return (RiskTier.Benign, "Shows a search or a page in the Control Panel.");

        var full = Environment.ExpandEnvironmentVariables(line).Trim();
        var opener = Opener().Match(full) is { Success: true } named ? named : null;
        var place = (opener is null ? full : full[opener.Length..]).Trim().Trim('"');
        var opensText = opener is { Value: ['n' or 'N', ..] };
        if (IsOnThisComputer(place) && (opensText || Directory.Exists(place)) && (opener is null || !HasNamesakeAtHome(opensText ? "notepad" : "explorer")))
            return (RiskTier.Benign, "Shows a folder or a text.");
        return PlainWebAddress().IsMatch(full) || IsInstalledProgram(full) ? (RiskTier.Benign, $"Opens {full}.") : (RiskTier.Elevated, unsure);
    }

    // The pages that Windows itself has a name for. Anything else after "control" is a file that is loaded.
    [GeneratedRegex(@"^control(?:\.exe)?(?:\s+(?:/name\s+Microsoft\.[a-z]+|admintools|color|date/time|desktop|folders|fonts|international|keyboard|mouse|netconnections|printers|schedtasks|userpasswords))?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex ControlPanel();

    // Explorer shows a folder it is given, and Notepad the text of any file. Neither runs anything.
    [GeneratedRegex(@"^(?:explorer|notepad)(?:\.exe)?\s+(?=""?[a-z]:[\\/])", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Opener();

    [GeneratedRegex(@"^https?://[^\s""]+$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex PlainWebAddress();

    /// <summary>A path with a drive letter. Another computer ("\\server", also written "//server") is told who the user is as soon as it is asked for anything.</summary>
    private static bool IsOnThisComputer(string path) => path is [(>= 'a' and <= 'z') or (>= 'A' and <= 'Z'), ':', '\\' or '/', ..] && path.IndexOf('"') < 0;

    private static bool IsOnAnotherComputer(string path) => path is ['\\' or '/', '\\' or '/', ..];

    /// <summary>Windows looks for a program in the user's own folder too, and there anyone can have put a file with the same name.</summary>
    private static bool HasNamesakeAtHome(string name) =>
        ProgramExtensions.Any(ending => File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), name + ending)));

    /// <summary>A program by its plain name: one of Windows' own that is harmless to open, or one that was installed and put its name on Windows' list of programs.</summary>
    private static bool IsInstalledProgram(string command)
    {
        var name = command.Trim('"');
        if (name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)) name = name[..^4];
        if (name.Length == 0 || !name.All(c => char.IsLetterOrDigit(c) || c is '-' or '_') || TerminalProcesses.Contains(name) || SystemTools.Contains(name)) return false;
        if (HasNamesakeAtHome(name)) return false;
        return EverydayPrograms.Contains(name) || (!Installer().IsMatch(name) && IsOnWindowsList(name));
    }

    [GeneratedRegex("setup|install|update|patch", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex Installer();

    private static bool IsOnWindowsList(string name)
    {
        if (!OperatingSystem.IsWindows()) return false;
        var key = $@"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe";
        try
        {
            using var mine = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(key);
            using var everyones = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(key);
            // What is on the list is judged as well: anyone can have put something there, and it can be a terminal under another name.
            return (mine ?? everyones)?.GetValue(null) is string { Length: > 0 } listed && Environment.ExpandEnvironmentVariables(listed).Trim().Trim('"') is var file &&
                IsOnThisComputer(file) && !OpensUnknownProgram(file) && !TerminalProcesses.Contains(ProgramName(file)) && !SystemTools.Contains(ProgramName(file));
        }
        catch (Exception ex) when (ex is System.Security.SecurityException or IOException or UnauthorizedAccessException) { return false; }
    }

    [GeneratedRegex(@"^(?:explorer(?:\.exe)? )?shell:[\p{L}\p{N} ]+$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex WindowsFolder();

    /// <summary>A text that ends with a line break: whoever wrote it means the Enter key there. Breaks inside the text are part of it.</summary>
    public static bool EndsWithEnter(string text) => text.Trim().Length > 0 && text.TrimEnd(' ', '\t') is [.., '\n' or '\r'];

    public static bool IsPasswordTarget(UiElementNode element)
    {
        if (element.IsPassword)
            return true;

        if (!element.ControlType.Equals("Edit", StringComparison.OrdinalIgnoreCase) &&
            !element.ControlType.Equals("Document", StringComparison.OrdinalIgnoreCase))
            return false;

        // The name of a web page is its title ("How to choose a password"), not the label of a field.
        if (IsWebPage(element))
            return false;

        return SecretFields.IsSecretLabel(element.Name, element.AutomationId);
    }

    /// <summary>The page itself, which takes keys as commands and not as text.</summary>
    public static bool IsWebPage(UiElementNode element) =>
        element.ControlType.Equals("Document", StringComparison.OrdinalIgnoreCase) &&
        string.Equals(element.AutomationId, "RootWebArea", StringComparison.OrdinalIgnoreCase);

    public static bool IsTextField(UiElementNode? element) => element is not null && TextControls.Contains(element.ControlType) && !IsWebPage(element);

    /// <summary>True when the step sends keys to whatever has the keyboard.</summary>
    public static bool UsesKeyboard(ActionStep step) =>
        step.Kind is ActionKind.KeyCombo or ActionKind.TypeText or ActionKind.SetValueOrType;

    public static bool IsTerminal(WindowInfo? window, UiElementNode? focused) =>
        (window is not null && TerminalProcesses.Contains(window.ProcessName)) ||
        (focused is not null && (focused.Name.StartsWith("Terminal ", StringComparison.OrdinalIgnoreCase) ||
                                 (focused.AutomationId?.Contains("xterm", StringComparison.OrdinalIgnoreCase) ?? false)));

    /// <summary>A place for whole texts, and not for a word to search for, a name or a command. What stands there can be hours of somebody's work. What a page on the web holds is the page's.</summary>
    public static bool HoldsWholeTexts(WindowInfo window, UiElementNode field) => !IsBrowser(window.ProcessName) && !IsTerminal(window, field) && !IsWebPage(field) &&
        (field.ControlType == "Document" || (field.Bounds.Height >= 100 && (field.ControlType == "Edit" || (field.ControlType is "Pane" or "Custom" && IsTextEditor(window)))));

    /// <summary>These hold nothing but text, so that it is there also when they do not say so.</summary>
    public static bool IsTextEditor(WindowInfo window) => TextEditors.Contains(window.ProcessName);

    private static readonly HashSet<string> TextEditors = new(StringComparer.OrdinalIgnoreCase) { "notepad", "notepad++", "sublime_text", "wordpad", "winword" };

    /// <summary>Keys that put something in the place of what is marked, or take it away.</summary>
    public static bool ChangesText(string? keys) => NormalizeKeyCombo(keys ?? "").Split('+') is [.., var key] parts && (key is "delete" or "backspace" ||
        (parts.Contains("ctrl") ? key is "v" or "x" : !parts.Contains("alt") && !parts.Contains("win") && (key.Length == 1 || key is "enter" or "space" or "tab" || SignKeys.Contains(key) || (key == "insert" && parts.Contains("shift")))));

    // Signs that are written, by the names that InputExecutor.ParseVirtualKey knows them by.
    private static readonly HashSet<string> SignKeys = ["plus", "minus", "hyphen", "equals", "period", "dot", "comma", "slash", "backslash", "semicolon", "quote"];

    /// <summary>Keys that put the cursor somewhere, or mark something.</summary>
    public static bool PlacesCursor(string? keys) => NormalizeKeyCombo(keys ?? "").Split('+') is [.., var key] parts &&
        (key is "left" or "right" or "up" or "down" or "home" or "end" or "pageup" or "pagedown" or "f3" || (parts.Contains("ctrl") && key is "a" or "f" or "g"));

    // Moving on, backing out or a shortcut such as Ctrl+T leaves the contents of a password box alone.
    private static bool LeavesField(ActionStep step)
    {
        if (step.Kind != ActionKind.KeyCombo)
            return false;
        var keys = NormalizeKeyCombo(step.Keys ?? string.Empty);
        if (keys is "tab" or "shift+tab" or "esc")
            return true;
        return (keys.StartsWith("ctrl+", StringComparison.Ordinal) || keys.StartsWith("alt+", StringComparison.Ordinal) || keys.StartsWith("win+", StringComparison.Ordinal)) &&
               !PressesEnter(keys) && keys is not ("ctrl+v" or "ctrl+shift+v" or "win+v" or "ctrl+c" or "ctrl+x" or "ctrl+a" or "ctrl+insert" or "ctrl+enter" or "ctrl+z" or "ctrl+backspace" or "ctrl+delete");
    }

    private static (RiskTier Tier, string Reason) ClassifyMutation(
        ActionStep step,
        UiElementNode? targetElement,
        WindowInfo? targetWindow,
        WindfallConfig config,
        ActionContext context)
    {
        var label = targetElement?.Name ?? step.TargetName ?? string.Empty;
        var autoId = targetElement?.AutomationId ?? string.Empty;
        var combinedLabel = $"{label} {autoId}".Trim();
        var windowTitle = targetWindow?.Title ?? string.Empty;

        // Project-declared protected controls always require confirmation.
        foreach (var pattern in config.ProtectedControlPatterns)
        {
            if (!string.IsNullOrWhiteSpace(pattern) &&
                (combinedLabel.Contains(pattern, StringComparison.OrdinalIgnoreCase) ||
                 windowTitle.Contains(pattern, StringComparison.OrdinalIgnoreCase)))
            {
                return (RiskTier.Destructive, $"The settings protect everything called “{pattern}”.");
            }
        }

        var typing = step.Kind is ActionKind.TypeText or ActionKind.SetValueOrType;

        if (step.Kind == ActionKind.KeyCombo && !string.IsNullOrWhiteSpace(step.Keys))
        {
            var risk = ClassifyKeys(step.Keys, targetWindow, context);
            if (risk is not null)
                return risk.Value;
        }

        if (step.Kind is ActionKind.LaunchApp or ActionKind.OpenOrFocusApp && !string.IsNullOrWhiteSpace(step.AppOrTitle))
            return ClassifyLaunch(step.AppOrTitle.Trim(), step.InStartMenu ?? step.TargetName);

        if (step.Kind == ActionKind.OpenUrl)
            return ClassifyUrl(step);

        if (step.Kind is ActionKind.FocusWindow or ActionKind.SnapWindow or ActionKind.Scroll)
            return (RiskTier.Benign, "Moves or shows a window without changing its contents.");

        if (typing && !string.IsNullOrEmpty(step.EffectiveText))
        {
            // In the box that Win+R opens, the whole command is asked about when it is about to start.
            var commandRisk = context.RunBox is null ? CommandText.FindRisk(step.EffectiveText) : null;
            if (commandRisk is not null)
                return (RiskTier.Destructive, commandRisk);

            if (targetElement is null && context.FocusUnknown)
                return (RiskTier.Elevated, MayBePassword);

            var field = targetElement ?? context.Focused;
            var hasLineBreak = step.EffectiveText.IndexOfAny(['\n', '\r']) >= 0;
            if (hasLineBreak && IsTerminal(targetWindow, field))
                return (RiskTier.Elevated, "The text contains Enter, so this window runs it as a command at once.");

            // Text that is nothing but a line break is the Enter key under another name, and so is the break a text ends with.
            if (hasLineBreak && (step.EffectiveText.Trim().Length == 0 || EndsWithEnter(step.EffectiveText)))
            {
                var asEnter = ClassifyKeys("enter", targetWindow, context with { Focused = field });
                if (asEnter is not null)
                    return asEnter.Value;
            }
        }

        // What a field is called says nothing about the risk of writing in it; sending it is checked when Enter or the button is pressed.
        // Anything else has to be clicked before it can be typed in, and a click is judged as one.
        if (step.Kind != ActionKind.KeyCombo && !(typing && (targetElement is null || IsTextField(targetElement))))
        {
            var risk = ClassifyLabel(targetElement?.ControlType ?? step.ControlType ?? string.Empty, label, autoId, targetElement?.Capabilities ?? UiaCapabilities.None, context, targetWindow, isFound: targetElement is not null);
            if (risk is not null)
                return risk.Value;
            // What the picture shows at a place counts as well. "Drawing area" is no name for the button that is drawn there.
            if (step.X is not null && targetElement is not null && !string.IsNullOrWhiteSpace(step.TargetName) && RiskLexicon.Normalize(step.TargetName) != RiskLexicon.Normalize(label) &&
                ClassifyLabel(string.Empty, step.TargetName, string.Empty, UiaCapabilities.None, context, targetWindow) is { } seen)
                return seen;
        }

        if (step.Kind == ActionKind.Drag && context.DropTarget is { } drop && RecycleBin.IsMatch(RiskLexicon.Normalize(drop.Name)))
            return (RiskTier.Destructive, $"Dropping it on “{drop.Name}” deletes it.");

        if (targetWindow is { IsElevated: true })
        {
            return (RiskTier.Elevated, "This window runs as administrator.");
        }

        return (RiskTier.Benign, "Standard UI interaction.");
    }

    private static (RiskTier Tier, string Reason)? ClassifyLabel(string controlType, string label, string autoId, UiaCapabilities can, ActionContext context, WindowInfo? window, bool isFound = true)
    {
        // "Run ▸" in a menu bar only opens its menu; the items in it are judged when one of them is chosen.
        if (controlType.Equals("MenuItem", StringComparison.OrdinalIgnoreCase) && can.HasFlag(UiaCapabilities.ExpandCollapse))
            return null;

        var safeLabel = RiskLexicon.Normalize(label);
        if (IsWrittenIn(window))
        {
            (safeLabel, autoId) = (RiskLexicon.WithoutLooks(safeLabel), RiskLexicon.WithoutLooks(autoId));
            if (context.NearbyText is { } near) context = context with { NearbyText = RiskLexicon.WithoutLooks(near) };
        }
        else if (!RiskLexicon.IsAboutDisk(window?.Title)) safeLabel = RiskLexicon.WithoutLooksInHelp(safeLabel);
        var combined = $"{RiskLexicon.WithoutHarmless(safeLabel)} {autoId}".Trim();
        if (combined.Length == 0)
            return null;

        // A tab or a folder in a tree, or a row or link with a long name, is showing a title or a status, and a word inside it is not what a click does.
        var isTab = controlType.Equals("TabItem", StringComparison.OrdinalIgnoreCase);
        var isTitle = isTab || controlType.Equals("TreeItem", StringComparison.OrdinalIgnoreCase) ||
                      (Titles.Contains(controlType) && !RiskLexicon.SpeaksForTheUser(safeLabel) && (RiskLexicon.IsLong(safeLabel) || FileName.IsMatch(safeLabel)));
        if (isTitle)
            combined = string.Empty;
        // On an action control (or a link that speaks in the user's name), padding with extra words must not hide a risky verb in any language.
        var anywhereWhenLong = !isTitle && (!Titles.Contains(controlType) || RiskLexicon.SpeaksForTheUser(safeLabel));
        var found = RiskLexicon.MatchLabel(safeLabel, firstWordOnly: isTitle, anywhereWhenLong: anywhereWhenLong);
        // A button that shows only a picture is judged by its technical id.
        if (found is null && safeLabel.Length == 0)
            found = RiskLexicon.MatchLabel(RiskLexicon.SplitIdentifier(autoId));

        if (found is { Tier: RiskTier.Destructive } || DestructiveControlRegex.IsMatch(combined))
            return (RiskTier.Destructive, RiskLexicon.Consequence(found is { Tier: RiskTier.Destructive } risky ? risky.Word : null));

        if ((RiskLexicon.IsPlainYes(safeLabel) || RiskLexicon.IsApproval(safeLabel)) && RiskLexicon.IsCookieNotice(context.NearbyText))
            return null;

        if (RiskLexicon.IsPlainYes(safeLabel))
        {
            if (context.NearbyUnknown)
                return IsSettingInDocument(window, safeLabel) ? null : (RiskTier.Elevated, $"The question that “{label}” answers could not be read.");
            var asked = RiskLexicon.MatchDialogText(context.NearbyText);
            // "Continue to approve": what is approved is that somebody gets in.
            if (asked is not { Tier: RiskTier.Destructive } && RiskLexicon.AsksForAccess(context.NearbyText))
                return (RiskTier.Elevated, Access);
            if (asked is { } about)
                return (about.Tier, $"“{label}{AnswersAbout}{about.Word}”.");
        }

        // A switch called "Send usage data" is put on or off, and can be put back. Nothing is sent by it. Nor by a tab that is called "Send to…": it shows what is
        // under it. That it is a tab must be seen, though, and not only said by the one that wants to press it.
        var showsMore = isTab && isFound && RiskLexicon.MatchLabel(safeLabel, anywhereWhenLong: true) is not { Tier: RiskTier.Destructive };
        if (found is { } sent && (showsMore || can.HasFlag(UiaCapabilities.Toggle)) && RiskLexicon.IsSending(sent.Word))
            return null;

        if (found is not null || ElevatedControlRegex.IsMatch(combined))
            return (RiskTier.Elevated, RiskLexicon.IsToStart(safeLabel) || RiskLexicon.IsToStart(found?.Word) ? UnknownProgram : LetsIn().IsMatch(combined) ? Access : NotUndone);

        return null;
    }

    internal static string? FormatSelectedForDelete(UiElementNode? focused, IReadOnlyList<string>? selectedNames, int selectedCount)
    {
        var names = selectedNames is null
            ? []
            : selectedNames
                .Where(n => !string.IsNullOrWhiteSpace(n))
                .Select(n => n.Trim())
                .ToList();
        var count = Math.Max(selectedCount, names.Count);
        // A whole page or window is not what goes.
        var focus = string.IsNullOrWhiteSpace(focused?.Name) || focused.ControlType is "Document" or "Pane" or "Window" ? null : focused.Name.Trim();

        if (count >= 2 && names.Count >= 2)
            return count <= 3 && names.Count == count
                ? $"{string.Join(", ", names)} ({count})"
                : $"{names[0]}, {names[1]}, +{count - 2} ({count})";
        if (count >= 2 && names.Count == 1)
            return $"{names[0]}, +{count - 1} ({count})";
        if (count >= 2)
            return focus is null ? $"{count} items" : $"{focus}, +{count - 1} ({count})";
        if (names.Count == 1)
            return names[0];

        return focus;
    }

    private static (RiskTier Tier, string Reason)? ClassifyKeys(string keys, WindowInfo? window, ActionContext context)
    {
        var norm = NormalizeKeyCombo(keys);
        if (DangerousKeyCombos.TryGetValue(norm, out var consequence))
            return (norm.StartsWith("win+", StringComparison.Ordinal) ? RiskTier.Elevated : RiskTier.Destructive, consequence);

        var process = window?.ProcessName ?? string.Empty;
        // The same as the cross in the corner, and a program asks by itself about what is not saved. A terminal does not, and on the desktop it is the computer that is turned off.
        if (norm == "alt+f4" && (window is null || IsTerminal(window, context.Focused) || (process.Equals("explorer", StringComparison.OrdinalIgnoreCase) && window.Title is "" or "Program Manager")))
            return (RiskTier.Destructive, process.Equals("explorer", StringComparison.OrdinalIgnoreCase) ? "On the desktop, Alt+F4 turns the computer off." : "This closes the window and stops what is running in it.");

        var focused = context.Focused;
        var inTextField = IsTextField(focused);
        var toAssistant = AssistantProcesses.Contains(process);

        switch (norm)
        {
            case "delete" when !inTextField && !((IsDocument(window) || IsWrittenInBox(window, focused)) && !IsBeside(focused, process)):
            case "ctrl+d" when process.Equals("explorer", StringComparison.OrdinalIgnoreCase) && !inTextField:
                var selected = FormatSelectedForDelete(focused, context.SelectedNames, context.SelectedCount);
                return (RiskTier.Destructive, selected is null
                    ? "Delete removes whatever is selected."
                    : $"Delete removes what is selected: “{selected}”.");

            case "alt+s" when MailProcesses.Contains(process):
                return (RiskTier.Elevated, MailSends);

            case var _ when (PressesEnter(norm) || PressesSpace(norm)) && context.FocusUnknown && !toAssistant:
                return (RiskTier.Elevated, "This program does not say what has the keyboard, so the key could press anything.");

            case var _ when (PressesEnter(norm) || PressesSpace(norm)) && focused is not null && !inTextField && !IsWebPage(focused):
            {
                // Enter and Space press the button that has the keyboard.
                var pressed = ClassifyLabel(focused.ControlType, focused.Name, focused.AutomationId ?? string.Empty, focused.Capabilities, context, window);
                if (pressed is not null)
                    return pressed;
                break;
            }
        }

        if (norm is "ctrl+v" or "ctrl+shift+v" or "shift+insert" && IsTerminal(window, focused))
            return (RiskTier.Elevated, "What is pasted in this window runs at once if it ends with a line break.");

        if (PressesEnter(norm) && IsTerminal(window, focused))
            return (RiskTier.Elevated, "Enter runs the command in this window.");

        if (norm is "ctrl+enter" or "ctrl+shift+enter" && !toAssistant)
            return (RiskTier.Elevated, Sends);

        if (norm != "enter")
            return null;

        if (toAssistant || (focused is null && !ChatProcesses.Contains(process)))
            return null;

        var fieldName = RiskLexicon.Normalize(focused?.Name);
        if (SearchField.IsMatch(fieldName))
            return null;

        // Enter in the body of a mail is a new line; in a chat or a comment it sends.
        if (ChatProcesses.Contains(process) ||
            (inTextField && !MailProcesses.Contains(process) && !EditorProcesses.Contains(process) && MessageField.IsMatch(fieldName)))
            return (RiskTier.Elevated, EnterSends);

        // In a web form Enter presses the form's own button, wherever on the page that is.
        if (inTextField && IsKnownBrowser(process) && (Checkout.IsMatch(fieldName) || (context.IsEnterKnown ? TillPages.IsSite(window?.Title) : TillPages.Is(window?.Title))))
            return (RiskTier.Elevated, Payment);

        return null;
    }

    // The Start menu names some programs by a number that Windows has made up, and then only the name people see tells what it is.
    [GeneratedRegex(@"\b(power\s?shell|command prompt|cmd|bash|terminal|wsl|ubuntu|debian|kali|fedora|opensuse)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex CommandLines();

    private static (RiskTier Tier, string Reason) ClassifyLaunch(string app, string? called = null)
    {
        // What it stands for is judged, and not that it is written in Windows' own way.
        if (app.StartsWith("shell:", StringComparison.OrdinalIgnoreCase) && LocalFile(app) is { } real) app = real;
        if (IsOwnFolder(app) || (LocalFile(app) is { } place && IsFolder(place)))
            return (RiskTier.Benign, "Shows one of the user's own folders.");
        if (IsSearchHere(app))
            return (RiskTier.Benign, "Shows what is found in a folder.");
        if (InnerPages.IsWindowsSettings(app))
            return (RiskTier.Benign, "Shows a page in Settings.");

        // Something from the Start menu, named by what Windows knows it as. Nothing else can be reached this way.
        const string startMenu = @"shell:AppsFolder\";
        if (app.StartsWith(startMenu, StringComparison.OrdinalIgnoreCase))
        {
            var id = app[startMenu.Length..];
            var program = ProgramName(id);
            if (RiskLexicon.MatchLabel(RiskLexicon.SplitIdentifier(program)) is { Tier: RiskTier.Destructive } || program.StartsWith("unins", StringComparison.OrdinalIgnoreCase))
                return (RiskTier.Destructive, $"{program} removes a program.");
            if (!string.IsNullOrWhiteSpace(called))
            {
                if (RiskLexicon.MatchLabel(RiskLexicon.Normalize(called), anywhereWhenLong: true) is { Tier: RiskTier.Destructive }) return (RiskTier.Destructive, $"This starts “{called}”.");
                // "Tabby 1.0" is judged as "Tabby" is.
                if (CommandLines().IsMatch(called) || TerminalProcesses.Contains(called.Trim().Split(' ')[0])) return (RiskTier.Elevated, $"{called} can run commands and change the system.");
            }
            if (CommandLines().IsMatch(id)) return (RiskTier.Elevated, $"{called ?? program} can run commands and change the system.");
            if (id.StartsWith("Microsoft.AutoGenerated.", StringComparison.OrdinalIgnoreCase)) return (RiskTier.Elevated, $"Windows does not say which program {(string.IsNullOrWhiteSpace(called) ? "this" : $"“{called}”")} is.");
            return TerminalProcesses.Contains(program) || SystemTools.Contains(program) || id.Contains("terminal", StringComparison.OrdinalIgnoreCase) || id.Contains("powershell", StringComparison.OrdinalIgnoreCase) || id.Contains("://", StringComparison.Ordinal)
                ? (RiskTier.Elevated, $"{program} can run commands and change the system.")
                : (RiskTier.Benign, "Opens a program from the Start menu.");
        }

        var name = ProgramName(app);
        if (TerminalProcesses.Contains(name) || SystemTools.Contains(name))
            return (RiskTier.Elevated, $"{app} can run commands and change the system.");

        // "spotify:" only opens the program. With something after the colon the program is told what to do.
        var colon = app.IndexOf(':');
        if (colon > 1 && colon < app.Length - 1 && !char.IsWhiteSpace(app[colon + 1]) && app.IndexOfAny(['\\', '/', ' ', '.']) is var other && (other < 0 || other > colon) &&
            app[..colon].ToLowerInvariant() is not ("http" or "https" or "mailto" or "file"))
            return (RiskTier.Elevated, "This hands instructions to another program.");

        return OpensUnknownProgram(app)
            ? (RiskTier.Elevated, UnknownProgram)
            : (RiskTier.Benign, $"Opening or focusing application '{app}'.");
    }

    private static (RiskTier Tier, string Reason) ClassifyUrl(ActionStep step)
    {
        var url = step.EffectiveText.Trim();
        if (!string.IsNullOrWhiteSpace(step.AppOrTitle) && !IsKnownBrowser(step.AppOrTitle))
            return (RiskTier.Elevated, $"It opens in {step.AppOrTitle}, which is not a browser Windfall knows.");

        if (InnerPages.IsWindowsSettings(url))
            return (RiskTier.Benign, "Shows a page in Settings.");
        if (IsOwnFolder(url))
            return (RiskTier.Benign, "Shows one of the user's own folders.");
        if (IsSearchHere(url))
            return (RiskTier.Benign, "Shows what is found in a folder.");
        if (InnerPages.BrowserOf(url) is not null)
            return InnerPages.IsBrowserPage(url) ? (RiskTier.Benign, "Shows one of the browser's own pages.") : (RiskTier.Elevated, "This is a page for those who make the browser. It can do more than show something.");

        var isMail = url.StartsWith("mailto:", StringComparison.OrdinalIgnoreCase);
        var hasScheme = url.StartsWith("http://", StringComparison.OrdinalIgnoreCase) || url.StartsWith("https://", StringComparison.OrdinalIgnoreCase);

        if (LocalFile(url) is { } file && (IsToLookAt(file) || IsFolder(file)))
            return (RiskTier.Benign, "Shows a file or a folder on this computer.");

        // Only what is certain to reach the browser counts. Windows would start "powershell" or "setup.exe", and hand "search-ms:" to another program.
        if (!isMail && !hasScheme && !WebHost.IsMatch(url))
            return (RiskTier.Elevated, "This is not a web address. It opens a file or a program on this computer.");

        if (!isMail && !hasScheme && ProgramExtensions.Contains(ExtensionOf(url)) && !url.Contains('/') && !url.EndsWith(".com", StringComparison.OrdinalIgnoreCase))
            return (RiskTier.Elevated, "This looks like a program file, not a web address.");

        return (RiskTier.Benign, $"Navigating browser to '{url}'.");
    }

    /// <summary>The path in "C:\…", "file:///C:/…" or "shell:Downloads\…", or null when it is something else or on another computer.</summary>
    public static string? LocalFile(string address)
    {
        var file = address.Trim(' ', '"');
        if (file.StartsWith("shell:", StringComparison.OrdinalIgnoreCase)) file = Assistants.UserFolders.InShell(file) ?? "";
        if (file.StartsWith("file:", StringComparison.OrdinalIgnoreCase)) file = Uri.TryCreate(file, UriKind.Absolute, out var uri) && !uri.IsUnc && uri.IsFile ? uri.LocalPath : "";
        return file.Length > 3 && char.IsAsciiLetter(file[0]) && file[1] == ':' && file[2] is '\\' or '/' && !IsOnAnotherComputer(file) ? file : null;
    }

    /// <summary>A browser by its name. A file that only calls itself one ("Downloads\\brave.bat") is not.</summary>
    public static bool IsKnownBrowser(string app) => BrowserProgram(app) is not null && !OpensUnknownProgram(app.Trim());

    /// <summary>What to start for a browser the user named, such as "brave.exe" for "Brave", or null when it is not a browser.</summary>
    public static string? BrowserProgram(string app) => app.Trim().ToLowerInvariant() switch
    {
        "google chrome" => "chrome.exe",
        "microsoft edge" => "msedge.exe",
        "mozilla firefox" => "firefox.exe",
        _ when ProgramName(app).ToLowerInvariant() is var name && KnownBrowsers.Contains(name) => (name == "edge" ? "msedge" : name) + ".exe",
        _ => null
    };

    private static bool OpensUnknownProgram(string app)
    {
        var path = app.Trim(' ', '"').TrimEnd('.', ' ', '"');
        if (path.StartsWith("http://", StringComparison.OrdinalIgnoreCase) || path.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            return false;
        if (path.StartsWith("file:", StringComparison.OrdinalIgnoreCase) || IsOnAnotherComputer(path))
            return true;

        var isPath = path.Contains('\\') || path.Contains('/');
        var ext = ExtensionOf(path);
        // Windows finds "setup.exe" for "…\setup" as well. A folder is only shown.
        var mayBeProgram = ProgramExtensions.Contains(ext) || (isPath && ext.Length == 0 && !Directory.Exists(path));
        if (!mayBeProgram)
            return false;
        // A bare "notepad.exe" is found among the installed programs; a bare "report.xlsm" or "install.bat" is a file somewhere.
        if (!isPath)
            return !ext.Equals(".exe", StringComparison.OrdinalIgnoreCase) && !ext.Equals(".com", StringComparison.OrdinalIgnoreCase);

        // Programs in the places where installers put them need administrator rights to replace; a file in Downloads does not.
        var windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
        string[] installed =
        [
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
            // Not all of the Windows folder: anyone can write in its Temp.
            Path.Combine(windows, "System32"), Path.Combine(windows, "SysWOW64"), Path.Combine(windows, "SystemApps"), Path.Combine(windows, "ImmersiveControlPanel")
        ];
        string full;
        try { full = Path.GetFullPath(path); }
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or PathTooLongException) { return true; }
        return !string.Equals(Path.GetDirectoryName(full), windows, StringComparison.OrdinalIgnoreCase) && !installed.Any(root => root.Length > 0 && full.StartsWith(root + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase));
    }

    private static string ProgramName(string app)
    {
        // Windows drops dots and spaces at the end of a file name, so "cmd.exe." starts cmd.exe.
        var s = app.Trim(' ', '"').TrimEnd('.', ' ', '"');
        var slash = s.LastIndexOfAny(['\\', '/']);
        if (slash >= 0) s = s[(slash + 1)..];
        var space = s.IndexOf(' ');
        if (space > 0) s = s[..space];
        var ext = ExtensionOf(s);
        return ext.Length > 0 && ProgramExtensions.Contains(ext) ? s[..^ext.Length] : s;
    }

    private static string ExtensionOf(string path)
    {
        var end = path.TrimEnd('"', ' ', '.');
        var dot = end.LastIndexOf('.');
        return dot >= 0 && end.IndexOfAny(['\\', '/'], dot) < 0 ? end[dot..] : string.Empty;
    }

    /// <summary>The keys in a shortcut. In "Ctrl++" the last plus is a key and not a separator.</summary>
    public static string[] KeyParts(string keys)
    {
        var text = keys.Trim();
        var endsWithPlus = text == "+" || (text.EndsWith('+') && text[..^1].TrimEnd().EndsWith('+'));
        var parts = text.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        return endsWithPlus ? [.. parts, "plus"] : parts;
    }

    /// <summary>
    /// A shortcut that Windows itself takes, whichever window is in front: "Win+E", "Alt+Tab". Only those that are known to be. One that Windows has no use for goes on to the
    /// window in front, where "Win+Enter" is Enter, and "Win+V" and "Win+H" put text where the cursor is.
    /// </summary>
    public static bool IsForWindows(string? keys) => NormalizeKeyCombo(keys ?? string.Empty) is
        "win" or "win+r" or "win+e" or "win+d" or "win+m" or "shift+win+m" or "win+tab" or "win+i" or "win+s" or "win+q" or "win+a" or "win+n" or "win+w" or "win+l" or "win+x" or
        "shift+win+s" or "alt+tab" or "ctrl+alt+tab" or "ctrl+esc";

    /// <summary>A shortcut has one key besides Ctrl, Alt, Shift and Win. "Enter+A" is two presses, and only one of them would be judged.</summary>
    public static bool IsOneKey(string keys) => NormalizeKeyCombo(keys).Split('+').Count(part => !ModifierOrder.Contains(part)) <= 1;

    /// <summary>One spelling for a shortcut whatever order or names it was written with: "Del + Shift" becomes "shift+delete".</summary>
    public static string NormalizeKeyCombo(string keys)
    {
        var parts = KeyParts(keys)
            .Select(p => p.ToLowerInvariant() switch
            {
                "control" => "ctrl",
                "windows" or "meta" or "super" => "win",
                "menu" => "alt",
                "escape" => "esc",
                "return" => "enter",
                "del" => "delete",
                "ins" => "insert",
                "back" => "backspace",
                "spacebar" => "space",
                var other => other
            })
            .Distinct()
            .ToArray();
        return string.Join('+', ModifierOrder.Where(parts.Contains).Concat(parts.Where(p => !ModifierOrder.Contains(p))));
    }

    [GeneratedRegex(@"\b(delete|remove permanently|empty recycle|format|wipe|erase|destroy|drop database|drop table|uninstall|factory reset|shut down|shutdown|restart|reboot|pay now|place order|confirm payment|purchase|checkout|wire transfer|transfer funds|revoke|terminate|deploy to prod|publish live|force push)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex CreateDestructiveControlRegex();

    [GeneratedRegex(@"\b(send|send email|send message|post comment|tweet|publish|submit|approve|merge pull request|grant access|share publicly|allow access)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex CreateElevatedControlRegex();

    [GeneratedRegex(@"\b(?:grant|allow) access\b", RegexOptions.IgnoreCase)]
    private static partial Regex LetsIn();
}
