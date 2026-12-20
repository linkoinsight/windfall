using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Models;

namespace Windfall.Core.Safety;

/// <summary>What the decision needs to know beyond the step itself: where the keyboard is, what a drop lands on, and what a dialog is asking.</summary>
/// <param name="FocusUnknown">It was looked for and the program did not say. Not the same as nobody having looked.</param>
/// <param name="NearbyUnknown">The question next to a plain "OK" could not be read in time.</param>
/// <param name="IsEnterKnown">It is known what Enter does in the field, such as searching, so what the page is called says nothing more about it.</param>
public sealed record ActionContext(
    UiElementNode? Focused = null,
    UiElementNode? DropTarget = null,
    string? NearbyText = null,
    bool FocusUnknown = false,
    bool NearbyUnknown = false,
    bool IsEnterKnown = false);

public sealed partial class RiskPolicyEngine
{
    private static readonly Regex DestructiveControlRegex = CreateDestructiveControlRegex();
    private static readonly Regex ElevatedControlRegex = CreateElevatedControlRegex();

    private static readonly HashSet<string> DangerousKeyCombos = new(StringComparer.OrdinalIgnoreCase)
    {
        "shift+delete",
        "ctrl+alt+delete",
        "alt+f4",
        "win+r",
        "win+l",
        "win+x"
    };

    private static readonly string[] ModifierOrder = ["ctrl", "alt", "shift", "win"];

    private static readonly HashSet<string> TerminalProcesses = new(StringComparer.OrdinalIgnoreCase)
    {
        "windowsterminal", "wt", "cmd", "powershell", "powershell_ise", "pwsh", "conhost", "openconsole", "wezterm-gui", "alacritty", "mintty", "hyper", "tabby", "putty", "bash", "wsl"
    };

    private static readonly HashSet<string> SystemTools = new(StringComparer.OrdinalIgnoreCase)
    {
        "regedit", "regedt32", "reg", "diskpart", "mmc", "msconfig", "bcdedit", "taskschd", "schtasks", "gpedit", "secpol", "services", "diskmgmt", "compmgmt",
        "wscript", "cscript", "mshta", "rundll32", "regsvr32", "msiexec", "format", "shutdown", "vssadmin", "wmic", "cipher"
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

    private static readonly Regex RecycleBin = RiskLexicon.Words(["recycle bin", "trash", "papperskorgen", "papirkurven?", "papierkorb", "corbeille", "papelera", "cestino", "prullenbak", "roskakori", "kosz", "lixeira", .. RiskyWords.Of("bin")]);

    // "example.com", "example.com:8080/page" or "localhost:3000", with nothing that could be a path or another kind of address.
    private static readonly Regex WebHost = new(
        @"^(?:localhost|[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+)(?::\d{1,5})?(?:[/?#][^\s\\]*)?$", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static readonly Regex FileName = new(@"\.\p{L}[\p{L}\p{N}]{0,9}$", RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static readonly HashSet<string> Titles = new(StringComparer.OrdinalIgnoreCase) { "ListItem", "DataItem", "Hyperlink", "Link" };

    private static readonly HashSet<string> TextControls = new(StringComparer.OrdinalIgnoreCase) { "Edit", "Document", "ComboBox", "Spinner" };

    private static readonly HashSet<string> OwnFolders = new(StringComparer.OrdinalIgnoreCase) { "shell:Downloads", "shell:Personal", "shell:My Pictures", "shell:My Music", "shell:My Video", "shell:Desktop" };

    private static readonly string[] KnownBrowsers = ["chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "arc"];

    private static readonly HashSet<string> ProgramExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".msi", ".msp", ".msix", ".msixbundle", ".appx", ".appinstaller", ".bat", ".cmd", ".com", ".ps1", ".psm1", ".ps1xml", ".vbs", ".vbe", ".js", ".jse", ".ws", ".wsf",
        ".wsh", ".hta", ".scr", ".pif", ".reg", ".inf", ".lnk", ".jar", ".py", ".pyw", ".cpl", ".msc", ".url", ".dll", ".xll", ".chm", ".application",
        // Documents that can carry programs, and disk images that hide where their contents came from.
        ".docm", ".dotm", ".xlsm", ".xltm", ".xlam", ".pptm", ".ppsm", ".iso", ".img", ".vhd", ".vhdx"
    };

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

        // 3. Hard block: privacy-excluded windows (password managers, credential dialogs).
        if (targetWindow is not null &&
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
        var (tier, reason) = ClassifyMutation(step, targetElement, targetWindow, config, context);

        // 5. Apply active SafetyMode policy.
        return mode switch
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
    }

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

    private static bool IsTextField(UiElementNode? element) => element is not null && TextControls.Contains(element.ControlType) && !IsWebPage(element);

    /// <summary>True when the step sends keys to whatever has the keyboard.</summary>
    public static bool UsesKeyboard(ActionStep step) =>
        step.Kind is ActionKind.KeyCombo or ActionKind.TypeText or ActionKind.SetValueOrType;

    public static bool IsTerminal(WindowInfo? window, UiElementNode? focused) =>
        (window is not null && TerminalProcesses.Contains(window.ProcessName)) ||
        (focused is not null && (focused.Name.StartsWith("Terminal ", StringComparison.OrdinalIgnoreCase) ||
                                 (focused.AutomationId?.Contains("xterm", StringComparison.OrdinalIgnoreCase) ?? false)));

    // Moving on, backing out or a shortcut such as Ctrl+T leaves the contents of a password box alone.
    private static bool LeavesField(ActionStep step)
    {
        if (step.Kind != ActionKind.KeyCombo)
            return false;
        var keys = NormalizeKeyCombo(step.Keys ?? string.Empty);
        if (keys is "tab" or "shift+tab" or "esc")
            return true;
        return (keys.StartsWith("ctrl+", StringComparison.Ordinal) || keys.StartsWith("alt+", StringComparison.Ordinal) || keys.StartsWith("win+", StringComparison.Ordinal)) &&
               keys is not ("ctrl+v" or "ctrl+shift+v" or "win+v" or "ctrl+c" or "ctrl+x" or "ctrl+a" or "ctrl+insert" or "ctrl+enter" or "ctrl+z" or "ctrl+backspace" or "ctrl+delete");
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
            return ClassifyLaunch(step.AppOrTitle.Trim());

        if (step.Kind == ActionKind.OpenUrl)
            return ClassifyUrl(step);

        if (step.Kind is ActionKind.FocusWindow or ActionKind.SnapWindow or ActionKind.Scroll)
            return (RiskTier.Benign, "Moves or shows a window without changing its contents.");

        if (typing && !string.IsNullOrEmpty(step.EffectiveText))
        {
            var commandRisk = CommandText.FindRisk(step.EffectiveText);
            if (commandRisk is not null)
                return (RiskTier.Destructive, commandRisk);

            if (targetElement is null && context.FocusUnknown)
                return (RiskTier.Elevated, "This program does not say where the cursor is, so it could be in a password box.");

            var field = targetElement ?? context.Focused;
            var hasLineBreak = step.EffectiveText.IndexOfAny(['\n', '\r']) >= 0;
            if (hasLineBreak && IsTerminal(targetWindow, field))
                return (RiskTier.Elevated, "The text contains Enter, so this window runs it as a command at once.");

            // Text that is nothing but a line break is the Enter key under another name.
            if (hasLineBreak && step.EffectiveText.Trim().Length == 0)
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
            var risk = ClassifyLabel(targetElement?.ControlType ?? step.ControlType ?? string.Empty, label, autoId, targetElement?.Capabilities ?? UiaCapabilities.None, context);
            if (risk is not null)
                return risk.Value;
            // What the picture shows at a place counts as well. "Drawing area" is no name for the button that is drawn there.
            if (step.X is not null && targetElement is not null && !string.IsNullOrWhiteSpace(step.TargetName) &&
                ClassifyLabel(string.Empty, step.TargetName, string.Empty, UiaCapabilities.None, context) is { } seen)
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

    private static (RiskTier Tier, string Reason)? ClassifyLabel(string controlType, string label, string autoId, UiaCapabilities can, ActionContext context)
    {
        // "Run ▸" in a menu bar only opens its menu; the items in it are judged when one of them is chosen.
        if (controlType.Equals("MenuItem", StringComparison.OrdinalIgnoreCase) && can.HasFlag(UiaCapabilities.ExpandCollapse))
            return null;

        var safeLabel = RiskLexicon.Normalize(label);
        var combined = $"{RiskLexicon.WithoutHarmless(safeLabel)} {autoId}".Trim();
        if (combined.Length == 0)
            return null;

        // A tab or a folder in a tree, or a row or link with a long name, is showing a title or a status, and a word inside it is not what a click does.
        var isTitle = controlType.Equals("TabItem", StringComparison.OrdinalIgnoreCase) || controlType.Equals("TreeItem", StringComparison.OrdinalIgnoreCase) ||
                      (Titles.Contains(controlType) && !RiskLexicon.SpeaksForTheUser(safeLabel) && (RiskLexicon.IsLong(safeLabel) || FileName.IsMatch(safeLabel)));
        if (isTitle)
            combined = string.Empty;
        var found = RiskLexicon.MatchLabel(safeLabel, firstWordOnly: isTitle);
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
                return (RiskTier.Elevated, $"The question that “{label}” answers could not be read.");
            if (RiskLexicon.MatchDialogText(context.NearbyText) is { } asked)
                return (asked.Tier, $"“{label}” answers a question about “{asked.Word}”.");
            if (RiskLexicon.AsksForAccess(context.NearbyText))
                return (RiskTier.Elevated, "This lets somebody in to an account of yours, or tells them who you are.");
        }

        if (found is not null || ElevatedControlRegex.IsMatch(combined))
            return (RiskTier.Elevated, "You may not be able to undo this.");

        return null;
    }

    private static (RiskTier Tier, string Reason)? ClassifyKeys(string keys, WindowInfo? window, ActionContext context)
    {
        var norm = NormalizeKeyCombo(keys);
        if (DangerousKeyCombos.Contains(norm))
            return (RiskTier.Destructive, $"{keys} can close or delete something for good.");

        var process = window?.ProcessName ?? string.Empty;
        var focused = context.Focused;
        var inTextField = IsTextField(focused);
        var toAssistant = AssistantProcesses.Contains(process);

        switch (norm)
        {
            case "delete" when !inTextField:
            case "ctrl+d" when process.Equals("explorer", StringComparison.OrdinalIgnoreCase) && !inTextField:
                return (RiskTier.Destructive, focused is null
                    ? "Delete removes whatever is selected."
                    : $"Delete removes what is selected: “{focused.Name}”.");

            case "ctrl+enter" or "ctrl+shift+enter" when !toAssistant:
                return (RiskTier.Elevated, "Ctrl+Enter sends the message in most mail and chat programs.");

            case "alt+s" when MailProcesses.Contains(process):
                return (RiskTier.Elevated, "Alt+S sends the message in this mail program.");

            case "enter" or "space" when context.FocusUnknown && !toAssistant:
                return (RiskTier.Elevated, "This program does not say what has the keyboard, so the key could press anything.");

            case "enter" or "space" when focused is not null && !inTextField && !IsWebPage(focused):
            {
                // Enter and Space press the button that has the keyboard.
                var pressed = ClassifyLabel(focused.ControlType, focused.Name, focused.AutomationId ?? string.Empty, focused.Capabilities, context);
                if (pressed is not null)
                    return pressed;
                break;
            }
        }

        if (norm != "enter")
            return null;

        if (IsTerminal(window, focused))
            return (RiskTier.Elevated, "Enter runs the command in this window.");

        if (toAssistant || (focused is null && !ChatProcesses.Contains(process)))
            return null;

        var fieldName = RiskLexicon.Normalize(focused?.Name);
        if (SearchField.IsMatch(fieldName))
            return null;

        // Enter in the body of a mail is a new line; in a chat or a comment it sends.
        if (ChatProcesses.Contains(process) ||
            (inTextField && !MailProcesses.Contains(process) && !EditorProcesses.Contains(process) && MessageField.IsMatch(fieldName)))
            return (RiskTier.Elevated, "Enter sends the message.");

        // In a web form Enter presses the form's own button, wherever on the page that is.
        if (inTextField && IsKnownBrowser(process) && (Checkout.IsMatch(fieldName) || (context.IsEnterKnown ? TillPages.IsSite(window?.Title) : TillPages.Is(window?.Title))))
            return (RiskTier.Elevated, "Enter sends the form, and this looks like a payment page.");

        return null;
    }

    private static (RiskTier Tier, string Reason) ClassifyLaunch(string app)
    {
        if (OwnFolders.Contains(app))
            return (RiskTier.Benign, "Shows one of the user's own folders.");

        // Something from the Start menu, named by what Windows knows it as. Nothing else can be reached this way.
        const string startMenu = @"shell:AppsFolder\";
        if (app.StartsWith(startMenu, StringComparison.OrdinalIgnoreCase))
        {
            var id = app[startMenu.Length..];
            var program = ProgramName(id);
            if (RiskLexicon.MatchLabel(RiskLexicon.SplitIdentifier(program)) is { Tier: RiskTier.Destructive } || program.StartsWith("unins", StringComparison.OrdinalIgnoreCase))
                return (RiskTier.Destructive, $"{program} removes a program.");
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
            app[..colon].ToLowerInvariant() is not ("http" or "https" or "mailto" or "ms-settings" or "file"))
            return (RiskTier.Elevated, "This hands instructions to another program.");

        return OpensUnknownProgram(app)
            ? (RiskTier.Elevated, "This starts a program Windfall does not know.")
            : (RiskTier.Benign, $"Opening or focusing application '{app}'.");
    }

    private static (RiskTier Tier, string Reason) ClassifyUrl(ActionStep step)
    {
        var url = step.EffectiveText.Trim();
        if (!string.IsNullOrWhiteSpace(step.AppOrTitle) && !IsKnownBrowser(step.AppOrTitle))
            return (RiskTier.Elevated, $"It opens in {step.AppOrTitle}, which is not a browser Windfall knows.");

        var isMail = url.StartsWith("mailto:", StringComparison.OrdinalIgnoreCase);
        var hasScheme = url.StartsWith("http://", StringComparison.OrdinalIgnoreCase) || url.StartsWith("https://", StringComparison.OrdinalIgnoreCase);

        // Only what is certain to reach the browser counts. Windows would start "powershell" or "setup.exe", and hand "search-ms:" to another program.
        if (!isMail && !hasScheme && !WebHost.IsMatch(url))
            return (RiskTier.Elevated, "This is not a web address. It opens a file or a program on this computer.");

        if (!isMail && !hasScheme && ProgramExtensions.Contains(ExtensionOf(url)) && !url.Contains('/') && !url.EndsWith(".com", StringComparison.OrdinalIgnoreCase))
            return (RiskTier.Elevated, "This looks like a program file, not a web address.");

        return (RiskTier.Benign, $"Navigating browser to '{url}'.");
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
        if (path.StartsWith("file:", StringComparison.OrdinalIgnoreCase) || path.StartsWith(@"\\", StringComparison.Ordinal))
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
}
