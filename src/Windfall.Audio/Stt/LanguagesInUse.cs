namespace Windfall.Audio.Stt;

/// <summary>What Windows knows about how a person speaks.</summary>
/// <param name="Languages">The languages it is shown in, that they write in and that their keyboards are for, such as "sv-SE" and "en-US".</param>
/// <param name="Countries">Where they say they are, such as "SE".</param>
public sealed record LanguagesInUse(IReadOnlyCollection<string> Languages, IReadOnlyCollection<string> Countries);
