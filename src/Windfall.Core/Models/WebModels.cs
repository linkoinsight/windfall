namespace Windfall.Core.Models;

/// <summary>One thing to do on a page in the background.</summary>
/// <param name="Do">"open", "press", "type", "choose", "key", "scroll", "back", "wait", "read" or "sign_in".</param>
/// <param name="Id">The number of a control in the latest description of the page.</param>
/// <param name="Name">What that control is called, so that the right one is meant.</param>
/// <param name="Text">What to type, or which choice to take.</param>
/// <param name="Enter">Presses Enter after the text.</param>
/// <param name="Screens">How far to scroll down, or up when it is below zero.</param>
public sealed record WebStep(string Do, int? Id = null, string? Name = null, string? Text = null, string? Url = null, string? Key = null, bool Enter = false, double Screens = 1);

/// <param name="Label">What it is about, for the user to see while it is being done.</param>
/// <param name="Whole">Describes the whole page and not only what is in view.</param>
public sealed record WebRequest(IReadOnlyList<WebStep> Steps, string? Label = null, bool Whole = false, bool Picture = false)
{
    /// <summary>Whether it is the work in the background that asks. Only Windfall itself says so.</summary>
    [System.Text.Json.Serialization.JsonIgnore]
    public bool ForWork { get; init; }
}

/// <summary>The page in the background as it looks right now, for the user.</summary>
/// <param name="Picture">A JPEG picture of it, or of the part that a question is about.</param>
/// <param name="Mark">Where in the picture that which is about to be pressed is: left, top, width and height, as shares of the picture.</param>
/// <param name="IsCut">True when the page goes on above the picture.</param>
/// <param name="Round">How round its corners are, as a share of its height.</param>
public sealed record WebView(byte[] Picture, string Site, double[]? Mark = null, bool IsCut = false, double Round = 0);

/// <param name="Text">What was done, and the page as it is now.</param>
/// <param name="Changed">True when something was pressed or filled in, and pages were not only looked at.</param>
public sealed record WebResult(bool Succeeded, string Text, string? PictureBase64 = null, bool Changed = false);
