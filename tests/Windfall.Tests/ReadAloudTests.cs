using Windfall.Audio.Tts;
using Xunit;

namespace Windfall.Tests;

/// <summary>Answers read aloud in a natural voice.</summary>
public class ReadAloudTests
{
    [Theory]
    // Short ones sound better together.
    [InlineData("Done. Your snake game is open in your browser. Use the arrow keys, and press space to start again.", "Done. Your snake game is open in your browser.", "Use the arrow keys, and press space to start again.")]
    // Not after "p.m.", and a list does not run together.
    [InlineData("It leaves at 3 p.m. and takes two hours.", "It leaves at 3 p.m. and takes two hours.")]
    [InlineData("I made four folders:\n\n• Invoices\n• Drafts\n• Photos (4)", "I made four folders: Invoices. Drafts. Photos (4).")]
    [InlineData("Klart", "Klart.")]
    [InlineData("🎉 …\n\n")]
    public void IsSaidASentenceAtATime(string text, params string[] pieces) => Assert.Equal(pieces, NaturalVoice.Pieces(text));

    [Theory]
    [InlineData("Klart. Jag har öppnat spellistan 🎉", true)]
    [InlineData("Готово, файл сохранён.", true)]
    [InlineData("Ο φάκελος είναι έτοιμος.", true)]
    [InlineData("تم حفظ الملف.", true)]
    [InlineData("फ़ाइल सहेजी गई।", true)]
    [InlineData("파일을 저장했습니다.", true)]
    [InlineData("新しいファイルを保存しました。", true)]
    [InlineData("文件已保存。", false)]
    [InlineData("บันทึกไฟล์แล้ว", false)]
    [InlineData("הקובץ נשמר", false)]
    public void WhatItHasNotLearned_IsLeftToWindows(string text, bool hasLearned) => Assert.Equal(hasLearned, NaturalVoice.HasLearned(text));
}
