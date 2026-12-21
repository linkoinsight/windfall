using Windfall.Core.Models;
using Windfall.Core.Safety;
using Xunit;

namespace Windfall.Tests;

public sealed class BankPrivacyShieldTests
{
    private readonly WindfallConfig _config = new();
    private readonly RiskPolicyEngine _engine = new();

    [Theory]
    [InlineData("Swedbank - Mina konton - Google Chrome")]
    [InlineData("Swedbank - Mina konton - Work - Microsoft Edge")]
    [InlineData("Mina konton | Swedbank - Mozilla Firefox")]
    [InlineData("SEB - Mina sidor - Google Chrome")]
    [InlineData("Handelsbanken - Konton - Microsoft Edge")]
    [InlineData("Nordea - Översikt - Google Chrome")]
    [InlineData("Avanza - Min ekonomi - Brave")]
    [InlineData("Danske Bank - Account Overview - Microsoft Edge")]
    [InlineData("DNB - Min økonomi - Chrome")]
    [InlineData("ING - Mijn ING - Chrome")]
    [InlineData("Deutsche Bank - Kontostand - Firefox")]
    [InlineData("BNP Paribas - Mes comptes - Chrome")]
    [InlineData("Chase - Account Overview - Edge")]
    [InlineData("OP - Omat tilit - Chrome")]
    [InlineData("Mina konton - online.swedbank.se")]
    [InlineData("Start - online.swedbank.se")]
    [InlineData("Mina konton - online.swedbank.se - X - Google Chrome")]
    [InlineData("Mina konton - https://online.swedbank.se?next=1")]
    [InlineData("Swed\u200Bbank - Mina\u00AD konton - Microsoft\u200B Edge")]
    public void LoggedInBankTabs_AreBlockedByPrivacyShield_AlsoWithOlderConfig(string title)
    {
        Assert.True(BankPages.Is(title));
        Assert.True(ConfigLoader.IsWindowPrivacyExcluded("chrome", title, _config));

        var olderConfig = _config with { PrivacyExcludeTitlePatterns = ["incognito"] };
        Assert.True(ConfigLoader.IsWindowPrivacyExcluded("chrome", title, olderConfig));
    }

    [Theory]
    [InlineData("Swedbank aktiekurs - Google Search - Google Chrome")]
    [InlineData("Swedbank mina konton - Google Sök - Google Chrome")]
    [InlineData("Swedbank reports record profit - Reuters - Chrome")]
    [InlineData("Nordea - Wikipedia - Microsoft Edge")]
    [InlineData("SEB nyheter - Dagens Industri - Chrome")]
    [InlineData("GitHub - Account Overview - Google Chrome")]
    [InlineData("Shopping - Overview - Google Chrome")]
    [InlineData("OP - Overview - Google Chrome")]
    [InlineData("Step-wise - Overview - Chrome")]
    [InlineData("TrustRulesTests.cs - Visual Studio Code")]
    [InlineData("Complete your payment - PayPal")]
    [InlineData("Slutför betalning - Klarna")]
    [InlineData("Swedbank mina konton - Google Sök - Personal - Microsoft\u200B Edge")]
    [InlineData("Swedbank mina konton - Google Search - www.google.com")]
    [InlineData("Nordea - Wikipedia - sv.wikipedia.org")]
    [InlineData("SEB reports profit - www.reuters.com")]
    [InlineData("OTel Collector - Dashboard - Google Chrome")]
    [InlineData("Log Collector - Overview - Visual Studio Code")]
    [InlineData("Lunar Client - Login - Google Chrome")]
    [InlineData("Lunar Calendar - Overview - Google Chrome")]
    [InlineData("Car Chase - Overview - Google Chrome")]
    public void NonBankAndResearchPages_AreNotFalsePositives(string title)
    {
        Assert.False(BankPages.Is(title));
        Assert.False(ConfigLoader.IsWindowPrivacyExcluded("chrome", title, _config));
    }

    [Theory]
    [InlineData(SafetyMode.TieredLive)]
    [InlineData(SafetyMode.FullLive)]
    [InlineData(SafetyMode.DryRun)]
    public void RiskPolicyEngine_HardBlocksBankTab_AcrossAllSafetyModes(SafetyMode mode)
    {
        var bankWindow = new WindowInfo(
            Handle: 42,
            Title: "Swedbank - Mina konton - Google Chrome",
            ProcessName: "chrome",
            ProcessId: 1234,
            Bounds: new ScreenRect(0, 0, 1280, 800),
            IsForeground: true,
            IsMinimized: false,
            IsElevated: false,
            IsPrivacyExcluded: false);
        var step = new ActionStep(ActionKind.ClickXy, X: 100, Y: 100);

        var decision = _engine.Evaluate(step, targetElement: null, targetWindow: bankWindow, mode, _config);

        Assert.True(decision.HardBlocked);
        Assert.Equal(RiskTier.Forbidden, decision.Tier);
        Assert.False(decision.AllowedWithoutConfirm);
    }
}
