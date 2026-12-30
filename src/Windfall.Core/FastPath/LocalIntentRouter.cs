using System.Text.RegularExpressions;
using Windfall.Core.Languages;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Windfall.Core.Safety;

namespace Windfall.Core.FastPath;

/// <param name="IsGuess">The words after "write" are taken as they are, though they can just as well say what to write ("write three lines about winter"). For when there is no assistant to ask.</param>
public sealed record LocalFastPathMatch(
    string Description,
    IReadOnlyList<ActionStep> Steps,
    bool IsGuess = false);

/// <summary>
/// Tier 1 Semantic UIA & Conversational Reflex Engine (<50-150ms, 0 cloud tokens).
/// - Strips polite/natural conversational prefixes ("Can you please...", "Go ahead and...").
/// - Repairs common ASR phonetic near-misses ("note book" -> "notepad", "in bright" -> "and write").
/// - Resolves "Click <X>" / "Select <X>" directly against the 0ms in-RAM active UIA tree
///   (including bilingual English <-> Swedish Windows 11 UI synonyms!).
/// - Handles window snapping & dual-window tiling locally via Win32 SetWindowPos.
/// </summary>
public static partial class LocalIntentRouter
{
    // Only what people call a program that the Start menu calls something else, the browsers an address can be opened in, and Paint, which whoever is new is offered before the Start menu may have been read. All other programs are found there.
    private static readonly Dictionary<string, (string Exec, string ProcessHint, string Display)> AppAliases = new(StringComparer.OrdinalIgnoreCase)
    {
        ["notepad"] = ("notepad.exe", "notepad", "Notepad"),
        ["notebook"] = ("notepad.exe", "notepad", "Notepad"),
        ["note book"] = ("notepad.exe", "notepad", "Notepad"),
        ["notes"] = ("notepad.exe", "notepad", "Notepad"),
        ["anteckningar"] = ("notepad.exe", "notepad", "Notepad"),
        ["calculator"] = ("calc.exe", "calculatorapp", "Calculator"),
        ["calc"] = ("calc.exe", "calculatorapp", "Calculator"),
        ["kalkylator"] = ("calc.exe", "calculatorapp", "Calculator"),
        ["paint"] = ("mspaint.exe", "mspaint", "Paint"),
        ["explorer"] = ("explorer.exe", "explorer", "File Explorer"),
        ["file explorer"] = ("explorer.exe", "explorer", "File Explorer"),
        ["files"] = ("explorer.exe", "explorer", "File Explorer"),
        ["utforskaren"] = ("explorer.exe", "explorer", "File Explorer"),
        ["settings"] = ("ms-settings:", "systemsettings", "Settings"),
        ["inställningar"] = ("ms-settings:", "systemsettings", "Settings"),
        ["chrome"] = ("chrome.exe", "chrome", "Chrome"),
        ["google chrome"] = ("chrome.exe", "chrome", "Chrome"),
        ["edge"] = ("msedge.exe", "msedge", "Edge"),
        ["microsoft edge"] = ("msedge.exe", "msedge", "Edge"),
        ["browser"] = ("msedge.exe", "msedge", "Edge"),
        ["firefox"] = ("firefox.exe", "firefox", "Firefox"),
        ["vscode"] = ("code", "code", "VS Code"),
        ["vs code"] = ("code", "code", "VS Code")
    };

    // Bilingual English <-> Swedish UIA control synonyms for instant zero-token on-screen clicking.
    private static readonly Dictionary<string, string[]> UiControlSynonyms = new(StringComparer.OrdinalIgnoreCase)
    {
        ["file"] = ["fil", "file", "arkiv"],
        ["edit"] = ["redigera", "edit"],
        ["view"] = ["visa", "view"],
        ["new tab"] = ["lägg till ny flik", "ny flik", "new tab", "add new tab"],
        ["close tab"] = ["stäng flik", "close tab"],
        ["save"] = ["spara", "save"],
        ["save as"] = ["spara som", "save as"],
        ["settings"] = ["inställningar", "settings"],
        ["search"] = ["sök", "search", "find"],
        ["back"] = ["bakåt", "back"],
        ["forward"] = ["framåt", "forward"],
        ["refresh"] = ["uppdatera", "refresh", "reload"],
        ["close"] = ["stäng", "close"],
        ["cancel"] = ["avbryt", "cancel"],
        ["ok"] = ["ok", "okej"]
    };

    private static readonly WindfallMemoryStore DefaultMemory = new();

    /// <summary>A site that is to go by a name of its own: "remember my blog is example.com".</summary>
    public static bool TryMatchMemoryTeach(string rawTranscript, out string key, out string value)
    {
        key = string.Empty;
        value = string.Empty;
        if (string.IsNullOrWhiteSpace(rawTranscript))
            return false;

        var clean = NormalizeConversationalIntent(rawTranscript);
        var m = MemoryTeachRegex().Match(clean);
        if (!m.Success)
            return false;

        key = m.Groups["key"].Value.Trim().Trim('"', '\'');
        value = m.Groups["val"].Value.Trim().Trim('"', '\'');
        // "Remember that my sister is called Anna and write to her" takes somebody who understands it.
        return !string.IsNullOrEmpty(key) && !SecretFields.IsSecretLabel(key, null) && WindfallMemoryStore.TryNormalizeUrlOrDomain(value, out _);
    }

    private static string InEnglish(string said) => NormalizeConversationalIntent(SpokenCommands.ToEnglish(NormalizeConversationalIntent(said)) ?? said);

    /// <summary>Whether something on the screen is to be pressed that goes by a name, and nothing more.</summary>
    public static bool IsPress(string said) => !SpokenCommands.AsksForBackground(said) && ClickControlRegex().Match(InEnglish(said)) is { Success: true } press && !LooksComplexQuery(press.Groups["label"].Value);

    public static LocalFastPathMatch? TryMatch(
        string rawTranscript,
        IReadOnlyList<WindowInfo>? openWindows = null,
        UiTreeSnapshot? activeUiTree = null,
        WindfallMemoryStore? memory = null,
        IReadOnlyList<KnownApp>? apps = null)
    {
        if (string.IsNullOrWhiteSpace(rawTranscript) || SpokenCommands.AsksForBackground(rawTranscript))
            return null;

        // Continuous dictation mode is handled by the voice session; do not treat "dictate until I say stop" as one-shot text.
        if (SpokenCommands.TryMatchStartDictation(rawTranscript, out _))
            return null;

        // Explicit offline voice typing in all 26 languages ("skriv: …", "diktera …", "dictate …"), verbatim without phonetic rewrites.
        if (SpokenCommands.LiteralDictation(rawTranscript) is { } dictated)
        {
            return new LocalFastPathMatch(
                $"Type \"{Truncate(dictated, 28)}\"",
                [new ActionStep(ActionKind.SetValueOrType, Text: dictated, InTheirText: true)]);
        }

        var mem = memory ?? DefaultMemory;
        // The same commands in any of the languages Windfall hears. What is left is looked at as it was said.
        var clean = InEnglish(rawTranscript);
        if (string.IsNullOrWhiteSpace(clean) || AsksForWriting(clean) || AsksForWriting(NormalizeConversationalIntent(rawTranscript)))
            return null;

        // "Type" is what is done with the keys, and the words that follow are the ones to put down. "Write" is as often a request for a text, and so is its like in other languages.
        var isGuess = !SaysToTypeRegex().IsMatch(NormalizeConversationalIntent(rawTranscript));

        // 0A. Web Search Reflex: "search YouTube for <q>", "search Google for <q>"
        var searchMatch = WebSearchRegex().Match(clean);
        if (searchMatch.Success)
        {
            // "Look up how to reach each of them. Give me the addresses." Whoever only searches has done the least of it.
            if (SpokenCommands.GoesOn(searchMatch.Groups["q"].Value, SpokenLanguage.Detect(rawTranscript))) return null;
            var engine = searchMatch.Groups["engine"].Value.Trim().ToLowerInvariant();
            var query = searchMatch.Groups["q"].Value.Trim().Trim('"', '\'');
            if (!string.IsNullOrEmpty(query))
            {
                var url = engine == "youtube"
                    ? $"https://www.youtube.com/results?search_query={Uri.EscapeDataString(query)}"
                    : $"https://www.google.com/search?q={Uri.EscapeDataString(query)}";
                return new LocalFastPathMatch(
                    $"Search {(engine == "youtube" ? "YouTube" : "Google")}: {Truncate(query, 22)}",
                    [new ActionStep(ActionKind.OpenUrl, Url: url, OpenNewTabIfRunning: true)]);
            }
        }

        // 0B. Browser + URL Navigation: "open my Chrome and go to example.com", "open a new tab and open YouTube"
        var browserNav = BrowserAndNavigateRegex().Match(clean);
        if (browserNav.Success)
        {
            var browserKey = browserNav.Groups["browser"].Value.Trim();
            var siteRaw = browserNav.Groups["site"].Value.Trim();
            if (mem.TryResolveSiteOrUrl(siteRaw, out var resolvedUrl))
            {
                string? browserExe = null;
                // "The browser" is the one the person uses, whichever that is.
                if (browserKey is not "" && !browserKey.Equals("browser", StringComparison.OrdinalIgnoreCase) && AppAliases.TryGetValue(browserKey, out var bAlias))
                    browserExe = bAlias.Exec;

                return new LocalFastPathMatch(
                    $"Open {Truncate(resolvedUrl.Replace("https://", ""), 28)}",
                    [new ActionStep(ActionKind.OpenUrl, AppOrTitle: browserExe, Url: resolvedUrl, OpenNewTabIfRunning: true)]);
            }
        }

        // 0C. Direct "go to <site/url>" or "open <known site / domain>" (e.g. "open YouTube", "go to github.com")
        var directNav = DirectNavigateRegex().Match(clean);
        if (directNav.Success)
        {
            var verb = directNav.Groups["verb"].Value.Trim().ToLowerInvariant();
            var siteRaw = directNav.Groups["site"].Value.Trim();
            // For "open X", only route as URL if X is NOT a local desktop app alias ("notepad", "chrome", etc.)
            if ((verb != "open" || !AppAliases.ContainsKey(siteRaw)) &&
                mem.TryResolveSiteOrUrl(siteRaw, out var directUrl))
            {
                return new LocalFastPathMatch(
                    $"Open {Truncate(directUrl.Replace("https://", ""), 28)}",
                    [new ActionStep(ActionKind.OpenUrl, Url: directUrl, OpenNewTabIfRunning: true)]);
            }
        }

        // 1. Dual-window choreography: "put <appA> on the left and <appB> on the right"
        var dualSnap = DualWindowSnapRegex().Match(clean);
        if (dualSnap.Success)
        {
            var appA = ResolveWindowTarget(dualSnap.Groups["a"].Value.Trim());
            var sideA = ParseSnapSide(dualSnap.Groups["sideA"].Value);
            var appB = ResolveWindowTarget(dualSnap.Groups["b"].Value.Trim());
            var sideB = ParseSnapSide(dualSnap.Groups["sideB"].Value);
            if (sideA is not null && sideB is not null)
            {
                return new LocalFastPathMatch(
                    $"Snap {appA} {sideA} · {appB} {sideB}",
                    [
                        new ActionStep(ActionKind.SnapWindow, AppOrTitle: appA, Snap: sideA),
                        new ActionStep(ActionKind.SnapWindow, AppOrTitle: appB, Snap: sideB)
                    ]);
            }
        }

        // 2. Single-window snap / maximize / minimize
        var singleSnap = SingleWindowSnapRegex().Match(clean);
        if (singleSnap.Success)
        {
            var pos = ParseSnapVerb(singleSnap.Groups["verb"].Value, singleSnap.Groups["side"].Value);
            if (pos is not null)
            {
                var target = singleSnap.Groups["target"].Value.Trim();
                return new LocalFastPathMatch(
                    pos switch
                    {
                        WindowSnapPosition.Minimize or WindowSnapPosition.Maximize or WindowSnapPosition.Restore => $"{pos} the window",
                        _ => "Move the window"
                    },
                    [new ActionStep(ActionKind.SnapWindow, AppOrTitle: string.IsNullOrEmpty(target) ? null : ResolveWindowTarget(target), Snap: pos)]);
            }
        }

        // 3. "open/launch <app> and write/type <text>" (handles polite prefixes & phonetic near-misses!)
        // That is for something new, and not for what was left open there. What is typed into the window in front of them is.
        var openAndType = OpenAndTypeRegex().Match(clean);
        if (openAndType.Success)
        {
            var appKey = openAndType.Groups["app"].Value.Trim();
            var text = openAndType.Groups["text"].Value.Trim().Trim('"', '\'');
            if (AppAliases.TryGetValue(appKey, out var app) && !string.IsNullOrEmpty(text))
            {
                var isEditor = app.ProcessHint.Equals("notepad", StringComparison.OrdinalIgnoreCase);
                return new LocalFastPathMatch(
                    $"{app.Display} · Type \"{Truncate(text, 24)}\"",
                    [
                        new ActionStep(
                            ActionKind.OpenOrFocusApp,
                            AppOrTitle: app.Exec,
                            TargetName: app.ProcessHint,
                            OpenNewTabIfRunning: isEditor,
                            TimeoutMs: OpensWithinMs),
                        new ActionStep(ActionKind.SetValueOrType, Text: text)
                    ],
                    isGuess);
            }
            if (KnownApp.Find(appKey, apps) is { } installed && !string.IsNullOrEmpty(text))
                return new LocalFastPathMatch($"{installed.Name} · Type \"{Truncate(text, 24)}\"", [Start(installed), new ActionStep(ActionKind.SetValueOrType, Text: text)], isGuess);
        }

        // 4. "open/launch <app>"
        var openOnly = OpenOnlyRegex().Match(clean);
        if (openOnly.Success)
        {
            var appKey = openOnly.Groups["app"].Value.Trim();
            if (AppAliases.TryGetValue(appKey, out var app))
            {
                return new LocalFastPathMatch(
                    $"Open {app.Display}",
                    [
                        new ActionStep(
                            ActionKind.OpenOrFocusApp,
                            AppOrTitle: app.Exec,
                            TargetName: app.ProcessHint,
                            TimeoutMs: OpensWithinMs)
                    ]);
            }
            if (KnownApp.FindFolder(openOnly.Value[(openOnly.Value.IndexOf(' ') + 1)..]) is { } folder)
                return new LocalFastPathMatch($"Open {folder.Name}", [new ActionStep(ActionKind.LaunchApp, AppOrTitle: folder.Address, TimeoutMs: OpensWithinMs)]);
            if (KnownApp.Find(appKey, apps) is { } installed)
                return new LocalFastPathMatch($"Open {installed.Name}", [Start(installed)]);
        }

        // 5. "switch to / focus <window>"
        var focusMatch = FocusWindowRegex().Match(clean);
        if (focusMatch.Success)
        {
            var rawTarget = focusMatch.Groups["target"].Value.Trim();
            if (!string.IsNullOrEmpty(rawTarget))
            {
                var resolved = AppAliases.TryGetValue(rawTarget, out var alias) ? alias.ProcessHint : rawTarget;
                var display = AppAliases.TryGetValue(rawTarget, out var alias2) ? alias2.Display : rawTarget;
                if (openWindows is null || openWindows.Any(w =>
                    w.Title.Contains(display, StringComparison.OrdinalIgnoreCase) ||
                    w.Title.Contains(rawTarget, StringComparison.OrdinalIgnoreCase) ||
                    w.ProcessName.Contains(resolved, StringComparison.OrdinalIgnoreCase)))
                {
                    return new LocalFastPathMatch(
                        $"Focus {display}",
                        [new ActionStep(ActionKind.FocusWindow, AppOrTitle: resolved)]);
                }

                // "Go to Excel" while Excel is closed can only mean one thing.
                if (AppAliases.TryGetValue(rawTarget, out var closed))
                    return new LocalFastPathMatch($"Open {closed.Display}", [new ActionStep(ActionKind.OpenOrFocusApp, AppOrTitle: closed.Exec, TargetName: closed.ProcessHint, TimeoutMs: OpensWithinMs)]);
                if (KnownApp.Find(rawTarget, apps) is { } installed)
                    return new LocalFastPathMatch($"Open {installed.Name}", [Start(installed)]);
            }
        }

        // 6. Live On-Screen Semantic UIA Control Click ("click File", "press Save", "click New tab")
        var clickCtrl = ClickControlRegex().Match(clean);
        if (clickCtrl.Success)
        {
            var fullLabel = clickCtrl.Groups["full"].Value.Trim().Trim('"', '\'');
            var strippedLabel = clickCtrl.Groups["label"].Value.Trim().Trim('"', '\'');

            foreach (var candidateLabel in new[] { fullLabel, strippedLabel }.Distinct(StringComparer.OrdinalIgnoreCase))
            {
                if (string.IsNullOrEmpty(candidateLabel) || LooksComplexQuery(candidateLabel))
                    continue;

                var matchedNode = FindMatchingUiaElement(candidateLabel, activeUiTree);
                if (matchedNode is not null)
                {
                    return new LocalFastPathMatch(
                        $"Click '{matchedNode.Name}'",
                        [new ActionStep(ActionKind.InvokeOrClickId, ElementId: matchedNode.Id, TargetName: matchedNode.Name)]);
                }

                if (UiControlSynonyms.ContainsKey(candidateLabel))
                {
                    return new LocalFastPathMatch(
                        $"Click '{candidateLabel}'",
                        [new ActionStep(ActionKind.ClickSemantic, TargetName: candidateLabel)]);
                }
            }
        }

        // 6B. Compound "type/write <text> and press enter/tab" (<90ms zero-token dictation + submit!)
        var typeAndKey = TypeAndKeyRegex().Match(clean);
        if (typeAndKey.Success)
        {
            var text = typeAndKey.Groups["text"].Value.Trim().Trim('"', '\'');
            var keyRaw = typeAndKey.Groups["key"].Value.Trim().ToLowerInvariant();
            if (!string.IsNullOrEmpty(text) && !SpatialWriteInstructionRegex().IsMatch(text))
            {
                var keyName = keyRaw switch
                {
                    "return" or "enter" => "Enter",
                    "tab" => "Tab",
                    _ => "Esc"
                };
                return new LocalFastPathMatch(
                    $"Type \"{Truncate(text, 22)}\" + {keyName}",
                    [
                        new ActionStep(ActionKind.SetValueOrType, Text: text, InTheirText: true),
                        new ActionStep(ActionKind.KeyCombo, Keys: keyName, InTheirText: true)
                    ],
                    isGuess);
            }
        }

        // 7. "type/write <text>" directly into focused field (exclude spatial/contextual instructions like "write in this window...")
        var typeOnly = TypeOnlyRegex().Match(clean);
        if (typeOnly.Success)
        {
            var text = typeOnly.Groups["text"].Value.Trim().Trim('"', '\'');
            if (!string.IsNullOrEmpty(text) && !SpatialWriteInstructionRegex().IsMatch(text))
            {
                return new LocalFastPathMatch(
                    $"Type \"{Truncate(text, 28)}\"",
                    [new ActionStep(ActionKind.SetValueOrType, Text: text, InTheirText: true)],
                    isGuess);
            }
        }

        // 8. Instant zero-token desktop reflexes
        // First as it was said: "select all and delete" is a command of its own, not something to click on.
        return Reflex(NormalizeConversationalIntent(rawTranscript)) ?? Reflex(clean);
    }

    private static LocalFastPathMatch? Reflex(string command) => command.ToLowerInvariant() switch
    {
        "scroll down" => new LocalFastPathMatch("Scroll down", [new ActionStep(ActionKind.Scroll, ScrollDelta: -480)]),
        "scroll down more" or "page down" => new LocalFastPathMatch("Page down", [new ActionStep(ActionKind.KeyCombo, Keys: "PageDown")]),
        "scroll up" => new LocalFastPathMatch("Scroll up", [new ActionStep(ActionKind.Scroll, ScrollDelta: 480)]),
        "scroll up more" or "page up" => new LocalFastPathMatch("Page up", [new ActionStep(ActionKind.KeyCombo, Keys: "PageUp")]),
        "copy" or "copy that" => new LocalFastPathMatch("Copy", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+C")]),
        "paste" or "paste it" => new LocalFastPathMatch("Paste", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+V", InTheirText: true)]),
        "undo" or "undo that" => new LocalFastPathMatch("Undo", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Z")]),
        "redo" => new LocalFastPathMatch("Redo", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Y")]),
        "select all" => new LocalFastPathMatch("Select all", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+A")]),
        "select all and copy" or "copy all" or "copy everything" => new LocalFastPathMatch("Select all + Copy", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+A"), new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+C")]),
        "select all and delete" or "clear all" or "delete everything" => new LocalFastPathMatch("Select all + Clear", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+A"), new ActionStep(ActionKind.KeyCombo, Keys: "Backspace", InTheirText: true)]),
        "select all and cut" or "cut all" or "cut everything" => new LocalFastPathMatch("Select all + Cut", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+A"), new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+X", InTheirText: true)]),
        "save" or "save file" => new LocalFastPathMatch("Save", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+S")]),
        "new tab" or "open new tab" or "open a new tab" => new LocalFastPathMatch("New tab", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+T")]),
        "new file" or "new document" => new LocalFastPathMatch("New document", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+N")]),
        "close tab" => new LocalFastPathMatch("Close tab", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+W")]),
        "press enter" or "hit enter" or "enter" => new LocalFastPathMatch("Enter", [new ActionStep(ActionKind.KeyCombo, Keys: "Enter", InTheirText: true)]),
        "go back" => new LocalFastPathMatch("Back", [new ActionStep(ActionKind.KeyCombo, Keys: "Alt+Left")]),
        "go forward" => new LocalFastPathMatch("Forward", [new ActionStep(ActionKind.KeyCombo, Keys: "Alt+Right")]),
        "reopen tab" => new LocalFastPathMatch("Reopen tab", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Shift+T")]),
        "next tab" => new LocalFastPathMatch("Next tab", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Tab")]),
        "previous tab" => new LocalFastPathMatch("Previous tab", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Shift+Tab")]),
        "refresh" => new LocalFastPathMatch("Refresh", [new ActionStep(ActionKind.KeyCombo, Keys: "F5")]),
        "zoom in" => new LocalFastPathMatch("Zoom in", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl++")]),
        "zoom out" => new LocalFastPathMatch("Zoom out", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+-")]),
        "scroll to the top" => new LocalFastPathMatch("To the top", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+Home")]),
        "scroll to the bottom" => new LocalFastPathMatch("To the bottom", [new ActionStep(ActionKind.KeyCombo, Keys: "Ctrl+End")]),
        "volume up" => new LocalFastPathMatch("Volume up", [.. Enumerable.Repeat(new ActionStep(ActionKind.KeyCombo, Keys: "VolumeUp"), 5)]),
        "volume down" => new LocalFastPathMatch("Volume down", [.. Enumerable.Repeat(new ActionStep(ActionKind.KeyCombo, Keys: "VolumeDown"), 5)]),
        "mute" => new LocalFastPathMatch("Mute", [new ActionStep(ActionKind.KeyCombo, Keys: "VolumeMute")]),
        "play pause" => new LocalFastPathMatch("Play or pause", [new ActionStep(ActionKind.KeyCombo, Keys: "PlayPause")]),
        "next track" => new LocalFastPathMatch("Next song", [new ActionStep(ActionKind.KeyCombo, Keys: "NextTrack")]),
        "previous track" => new LocalFastPathMatch("Previous song", [new ActionStep(ActionKind.KeyCombo, Keys: "PreviousTrack")]),
        "take a screenshot" => new LocalFastPathMatch("Screenshot", [new ActionStep(ActionKind.KeyCombo, Keys: "Win+Shift+S")]),
        "minimize all" or "show desktop" => new LocalFastPathMatch("Show desktop", [new ActionStep(ActionKind.KeyCombo, Keys: "Win+D")]),
        _ => null
    };

    private static ActionStep Start(KnownApp app) =>
        new(ActionKind.OpenOrFocusApp, AppOrTitle: app.Address, TargetName: app.Name, TimeoutMs: OpensWithinMs);

    // It is not waited for longer than it takes. Some need many seconds on a computer that is busy.
    private const int OpensWithinMs = 8000;

    // "Write an email to Anna" asks for a text to be written; "write see you at eight" says what it is.
    private static readonly Regex WritingTask = new(
        @"^(?:type|write|skriv)\s+(?:(?:\S+\s+){0,3}?(?:e-?mails?|mails?|mejl(?:et)?|messages?|letters?|repl(?:y|ies)|answers?|texts?|notes?|poems?|stor(?:y|ies)|summar(?:y|ies)|posts?|essays?|lists?|code|scripts?|functions?|brev(?:et)?|meddelanden?|svar(?:et)?|texten?|dikt(?:en)?|sammanfattning(?:en)?|inlägg(?:et)?|lista(?:n)?|kod(?:en)?|nachricht|brief|antwort|zusammenfassung|gedicht|liste|courriel|lettre|message|réponse|résumé|poème|correo|carta|mensaje|respuesta|resumen|lettera|messaggio|risposta|riassunto|mensagem|resposta|resumo|bericht|antwoord|samenvatting|wiadomość|odpowiedź|podsumowanie|viesti|sähköposti|vastaus|письмо|сообщение|ответ|лист|повідомлення|відповідь)(?![\p{L}\p{N}])|(?:om|up|down|back|klart|ner|tillbaka|färdigt)\s|(?:i|in|på|im|dans|en|nel|в|у|w|v)\s+(?:det|den|detta|denna|this|that|diesem|der|ce|cet|cette|este|esta|questo|questa|этом|цьому|tym|tom)\s)",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    // "Write something polite to Anna", "skriv en kort hälsning till Per": a thing to make up, not the words to put down.
    private static readonly Regex SomethingToWrite = new(
        @"^(?:(?:write|skriv|schreibe?|écris|écrivez|escribe|escreve|escreva|scrivi|schrijf|napisz|kirjoita)\s+(?:something|some|anything|an?|two|three|four|five|några?t?|någonting|nåt|en|ett|et|två|tre|fyra|fem|noe|noget|etwas|eine?n?|quelque chose|une?|algo|una|um|uma|qualcosa|uno|iets|een|coś|jotain)\s+\S|type of\s)",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);

    private static bool AsksForWriting(string command) => WritingTask.IsMatch(command) || SomethingToWrite.IsMatch(command);

    /// <summary>The one control that fits the name, or null when none does or several fit equally well.</summary>
    public static UiElementNode? FindMatchingUiaElement(string query, UiTreeSnapshot? tree, string? preferredControlType = null)
    {
        var matches = FindBestMatches(query, tree, preferredControlType);
        return matches.Count == 1 ? matches[0] : null;
    }

    /// <summary>Every control that fits the name best. More than one means the name alone does not say which.</summary>
    public static IReadOnlyList<UiElementNode> FindBestMatches(string query, UiTreeSnapshot? tree, string? preferredControlType = null)
    {
        if (tree is null || tree.Elements.Count == 0 || string.IsNullOrWhiteSpace(query))
            return [];

        var candidates = CandidateNames(query);
        var best = new List<UiElementNode>();
        var bestScore = 60;

        foreach (var el in tree.Elements)
        {
            if (!el.IsEnabled || el.IsPassword || el.Bounds.IsEmpty)
                continue;

            var score = ScoreElementMatch(el, candidates, preferredControlType);
            if (score < bestScore)
                continue;
            if (score > bestScore)
                best.Clear();
            bestScore = score;
            best.Add(el);
        }

        if (best.Count < 2)
            return best;

        // A list row and the button inside it often carry the same name: that is one thing on the screen, not two.
        var parents = tree.Elements.ToDictionary(e => e.Id, e => e.ParentId);
        bool IsInside(UiElementNode inner, UiElementNode outer)
        {
            for (var p = inner.ParentId; p is int id; p = parents.GetValueOrDefault(id))
            {
                if (id == outer.Id) return true;
            }
            return false;
        }
        return best.Where(e => !best.Any(other => other.Id != e.Id && IsInside(other, e))).ToArray();
    }

    /// <summary>Whether the name a caller used can mean this control, allowing for "Send button", part of the name and the translated pairs.</summary>
    public static bool NamesAgree(string query, UiElementNode element)
    {
        var name = Simplify(element.Name);
        if (name.Length == 0)
            return true;
        var wanted = CandidateNames(query).Select(Simplify).Where(c => c.Length > 0).ToArray();
        if (wanted.Length == 0)
            return true;
        if (wanted.Any(w => name.Contains(w, StringComparison.Ordinal) || w.Contains(name, StringComparison.Ordinal)))
            return true;
        if (!string.IsNullOrEmpty(element.AutomationId) && element.AutomationId.Equals(query.Trim(), StringComparison.OrdinalIgnoreCase))
            return true;

        var nameWords = name.Split(' ').ToHashSet();
        return wanted.Any(w =>
        {
            var words = w.Split(' ').ToHashSet();
            return words.Count(nameWords.Contains) * 2 >= Math.Min(words.Count, nameWords.Count) && words.Overlaps(nameWords);
        });

        static string Simplify(string s) => string.Join(' ',
            new string(s.ToLowerInvariant().Select(c => char.IsLetterOrDigit(c) ? c : ' ').ToArray()).Split(' ', StringSplitOptions.RemoveEmptyEntries));
    }

    /// <summary>Whether it is called just that. Nobody says the colon after "File name:". The dots after "Print…" do count: they open the window that has "Print" in it.</summary>
    public static bool IsCalled(string name, string wanted)
    {
        return Bare(name).Equals(Bare(wanted), StringComparison.OrdinalIgnoreCase);

        static string Bare(string s) => s.Trim().TrimEnd(':', '：', ' ', '\u00a0') is { Length: > 0 } bare ? bare : s.Trim();
    }

    private static IReadOnlyList<string> CandidateNames(string query) =>
        UiControlSynonyms.TryGetValue(query.Trim(), out var syns) ? syns : [query.Trim()];

    private static int ScoreElementMatch(UiElementNode el, IReadOnlyList<string> candidates, string? preferredType)
    {
        var score = 0;
        foreach (var cand in candidates)
        {
            if (!string.IsNullOrEmpty(el.Name))
            {
                if (el.Name.Equals(cand, StringComparison.OrdinalIgnoreCase))
                    score = Math.Max(score, 100);
                else if (IsCalled(el.Name, cand))
                    score = Math.Max(score, 94); // Never as good as the whole name, unless another kind of control was asked for.
                else if (el.Name.StartsWith(cand, StringComparison.OrdinalIgnoreCase))
                    score = Math.Max(score, 82);
                else if (el.Name.Contains(cand, StringComparison.OrdinalIgnoreCase) && cand.Length >= 3)
                    score = Math.Max(score, 68);
            }

            if (!string.IsNullOrEmpty(el.AutomationId) &&
                el.AutomationId.Equals(cand, StringComparison.OrdinalIgnoreCase))
            {
                score = Math.Max(score, 90);
            }
        }

        if (score == 0) return 0;

        if (preferredType is not null && el.ControlType.Equals(preferredType, StringComparison.OrdinalIgnoreCase))
            score += 10;

        if (el.Capabilities != UiaCapabilities.None)
            score += 5;

        return score;
    }

    public static string NormalizeConversationalIntent(string raw)
    {
        var s = raw.Trim().TrimEnd('.', '!', '?').Trim();

        // Repair common ASR phonetic slips observed in live telemetry before parsing.
        s = NoteBookPhoneticRegex().Replace(s, "notepad");
        s = OpenMisheardAsARegex().Replace(s, "open $1 and write ");
        s = AndBrightPhoneticRegex().Replace(s, " and write ");

        // Strip polite conversational wrappers iteratively ("Hey Windfall, can you please ...").
        while (true)
        {
            var stripped = PolitePrefixRegex().Replace(s, "").TrimStart(' ', ',', ':');
            if (stripped.Length == s.Length || string.IsNullOrWhiteSpace(stripped))
                break;
            s = stripped;
        }

        return s.Trim();
    }

    private static string ResolveWindowTarget(string input) =>
        AppAliases.TryGetValue(input, out var alias) ? alias.ProcessHint : input;

    private static WindowSnapPosition? ParseSnapSide(string side) =>
        side.Trim().ToLowerInvariant() switch
        {
            "left" or "left side" => WindowSnapPosition.Left,
            "right" or "right side" => WindowSnapPosition.Right,
            _ => null
        };

    private static WindowSnapPosition? ParseSnapVerb(string verb, string side)
    {
        var v = verb.Trim().ToLowerInvariant();
        var s = side.Trim().ToLowerInvariant();
        if (v is "maximize" or "fullscreen") return WindowSnapPosition.Maximize;
        if (v is "minimize") return WindowSnapPosition.Minimize;
        if (v is "restore") return WindowSnapPosition.Restore;
        if (v is "center") return WindowSnapPosition.Center;
        return s switch
        {
            "left" => WindowSnapPosition.Left,
            "right" => WindowSnapPosition.Right,
            "top left" => WindowSnapPosition.TopLeft,
            "top right" => WindowSnapPosition.TopRight,
            "bottom left" => WindowSnapPosition.BottomLeft,
            "bottom right" => WindowSnapPosition.BottomRight,
            _ => null
        };
    }

    private static bool LooksComplexQuery(string label) =>
        label.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length > 4 ||
        label.Contains(" and ", StringComparison.OrdinalIgnoreCase) ||
        label.Contains(" where ", StringComparison.OrdinalIgnoreCase);

    private static string Truncate(string s, int max) =>
        s.Length <= max ? s : s[..(max - 1)] + "…";

    [GeneratedRegex(@"^(?:hey\s+windfall|windfall|can\s+you|could\s+you|would\s+you|will\s+you|please|go\s+ahead\s+and|i\s+want\s+you\s+to|i'd\s+like\s+you\s+to|just)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex PolitePrefixRegex();

    [GeneratedRegex(@"\bnote\s+book\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex NoteBookPhoneticRegex();

    [GeneratedRegex(@"^(?:a|in)\s+(notepad|notebook)\s+(?:in\s+bright|and\s+bright|and\s+right|in\s+right|and\s+write)\s+", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex OpenMisheardAsARegex();

    [GeneratedRegex(@"\s+(?:in\s+bright|and\s+bright|and\s+right)\s+", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex AndBrightPhoneticRegex();

    [GeneratedRegex(@"^(?:open|launch|start)\s+(?:the\s+|a\s+)?(?<app>[\p{L}\p{N}\s.+&-]+?)\s+(?:and|,?\s*then)\s+(?:write|type|say|enter|put)\s+(?<text>.+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex OpenAndTypeRegex();

    [GeneratedRegex(@"^(?:open|launch|start)\s+(?:the\s+|a\s+|my\s+)?(?<app>[\p{L}\p{N}\s.+&-]+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex OpenOnlyRegex();

    [GeneratedRegex(@"^(?:switch\s+to|focus|go\s+to|bring\s+up|activate)\s+(?:the\s+)?(?<target>[\p{L}\p{N}\s.\-_]+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex FocusWindowRegex();

    [GeneratedRegex(@"^(?:click|press|tap|select|hit|choose|toggle)\s+(?:on\s+)?(?:the\s+)?(?<full>(?<label>[\p{L}\p{N}\s+\-_]+?)(?:\s+(?:button|tab|menu|item|link))?)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex ClickControlRegex();

    [GeneratedRegex(@"^(?:put|snap|move|place)\s+(?<a>[a-zA-Z0-9\s]+?)\s+(?:on|to)\s+(?:the\s+)?(?<sideA>left|right)(?:\s+side)?\s+and\s+(?<b>[a-zA-Z0-9\s]+?)\s+(?:on|to)\s+(?:the\s+)?(?<sideB>left|right)(?:\s+side)?$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex DualWindowSnapRegex();

    [GeneratedRegex(@"^(?<verb>snap|maximize|minimize|restore|center)(?:\s+(?:the\s+)?(?:window|(?<target>[a-zA-Z0-9\s]+?)))?(?:\s+(?:to\s+the\s+|on\s+the\s+)?(?<side>top\s+left|top\s+right|bottom\s+left|bottom\s+right|left|right))?$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex SingleWindowSnapRegex();

    [GeneratedRegex(@"^(?:type|write|dictate|insert)\s+(?<text>.+?)\s+(?:and|,?\s*then)\s+(?:press|hit|push|tap|send)\s+(?<key>enter|return|tab|escape|esc)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex TypeAndKeyRegex();

    [GeneratedRegex(@"^(?:type|write|dictate|insert)\s+(?<text>.+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex TypeOnlyRegex();

    [GeneratedRegex(@"^type\b|^(?:open|launch|start)\s(?:(?!\s(?:and|then)\s).)+\s(?:and|then)\s+type\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex SaysToTypeRegex();

    [GeneratedRegex(@"^(?:it\s+)?(?:in|into|inside|on|at|there\b|here\b)\s+(?:this|that|the|my|your)\s+(?:window|box|field|input|chat|app|tab|page)\b", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex SpatialWriteInstructionRegex();

    [GeneratedRegex(@"^remember\s+(?:that\s+)?(?:my\s+)?(?<key>[a-zA-Z0-9\s\-_]{2,32}?)\s+(?:is|equals|=)\s+(?<val>.+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex MemoryTeachRegex();

    [GeneratedRegex(@"^search\s+(?<engine>youtube|google)\s+for\s+(?<q>.+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex WebSearchRegex();

    [GeneratedRegex(@"^(?:open|launch|start|in)\s+(?:my\s+|the\s+|a\s+)?(?:(?<browser>chrome|google\s+chrome|edge|microsoft\s+edge|firefox|browser)|new\s+tab)\s+and\s+(?:go\s+to|navigate\s+to|open|visit)\s+(?<site>.+)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex BrowserAndNavigateRegex();

    [GeneratedRegex(@"^(?<verb>go\s+to|navigate\s+to|visit|open)\s+(?:the\s+website\s+)?(?<site>[a-zA-Z0-9.\-:/]+(?:\s+dot\s+[a-zA-Z]{2,4})?|svt\s+play|google\s+calendar|google\s+drive)$", RegexOptions.IgnoreCase | RegexOptions.Compiled)]
    private static partial Regex DirectNavigateRegex();
}
