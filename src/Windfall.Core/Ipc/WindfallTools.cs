namespace Windfall.Core.Ipc;

/// <summary>The names of the tools Windfall gives an assistant. Each of them is judged by Windfall's own rules when it is used, and nothing else is.</summary>
public static class WindfallTools
{
    public static readonly IReadOnlySet<string> Names = new HashSet<string>(StringComparer.Ordinal)
    {
        "desktop_get_world", "desktop_list_windows", "desktop_inspect", "desktop_screenshot", "desktop_act_batch", "desktop_background_browser", "desktop_overlay_guide", "desktop_overlay_clear", Card,
        "desktop_safety_status", "desktop_speak", "desktop_session_control", "desktop_macro_list", "desktop_macro_run", "desktop_macro_save_last", "desktop_memory_list", "desktop_memory_remember", "desktop_memory_forget",
        Job, Later
    };

    /// <summary>For the assistant that talks with the user, and nobody else: hands a piece of work to one that does it in the background.</summary>
    public const string Job = "desktop_job";

    /// <summary>For the same one only: reminders, and what is to be done at a time to come.</summary>
    public const string Later = "desktop_later";

    /// <summary>Tells the program with the tools what the assistant that started it is for (<see cref="Assistants.AssistantRole"/>). Without it, it is an app that Windfall did not start.</summary>
    public const string RoleVariable = "WINDFALL_ROLE";

    /// <summary>Tells the same program which conversation it was started for, so that it can say when the assistant has the tools there (<see cref="IpcMethods.Ready"/>).</summary>
    public const string ConversationVariable = "WINDFALL_CONVERSATION";

    /// <summary>Whether that is about being seen in recordings, and then whether Windfall is to be.</summary>
    public static bool? Recording(string? action) => action switch { "show_in_recordings" => true, "hide_in_recordings" => false, _ => null };

    /// <summary>What an assistant asks for when the user wants to see Windfall's settings, or what it remembers: it cannot press Windfall's own buttons.</summary>
    public const string OpenSettings = "open_settings", ShowMemory = "show_memory";

    /// <summary>No tool of the assistant's, so it is not told of it. The program it runs in uses it before a step that can change a file (<see cref="Undo.UndoTrail.Before"/>).</summary>
    public const string Keep = "desktop_keep";

    /// <summary>For an app that Windfall did not start. What Windfall's own assistants answer is shown anyway.</summary>
    public const string Card = "desktop_show_card";

    // About the talk with the user, which goes on somewhere else than in the background. What is to be remembered is told there too.
    private static readonly HashSet<string> OnlyInTalk = ["desktop_speak", "desktop_macro_save_last", "desktop_memory_list", "desktop_memory_remember", "desktop_memory_forget"];

    /// <summary>Whether an assistant with that role has any use for the tool.</summary>
    public static bool IsFor(string tool, string? role) => role switch
    {
        nameof(Assistants.AssistantRole.Talk) => tool is not Card,
        nameof(Assistants.AssistantRole.Work) => tool is not (Job or Later or Card) && !OnlyInTalk.Contains(tool),
        _ => tool is not (Job or Later or "desktop_memory_forget")
    };
}
