namespace Windfall.Core.Ipc;

/// <summary>The names of the tools Windfall gives an assistant. Each of them is judged by Windfall's own rules when it is used, and nothing else is.</summary>
public static class WindfallTools
{
    public static readonly IReadOnlySet<string> Names = new HashSet<string>(StringComparer.Ordinal)
    {
        "desktop_get_world", "desktop_list_windows", "desktop_inspect", "desktop_screenshot", "desktop_act_batch", "desktop_background_browser", "desktop_overlay_guide", "desktop_overlay_clear", "desktop_show_card",
        "desktop_safety_status", "desktop_speak", "desktop_session_control", "desktop_macro_list", "desktop_macro_run", "desktop_macro_save_last", "desktop_memory_list", "desktop_memory_remember", "desktop_memory_forget"
    };
}
