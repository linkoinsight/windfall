using System.Globalization;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Windfall.Core.Formatting;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Brushes = System.Windows.Media.Brushes;
using FlowDirection = System.Windows.FlowDirection;
using MouseEventArgs = System.Windows.Input.MouseEventArgs;
using Point = System.Windows.Point;
using Size = System.Windows.Size;

namespace Windfall.Daemon.UI;

/// <summary>Whose turn it is on the computer while Windfall works. Once it has used the screen for something, that goes for the rest of it.</summary>
public enum Turn { Unknown, Theirs, Windfalls }

public enum Face { Rest, Listening, Hearing, Working, Done, Notice, Trouble, Paused, Stopped, Guide, Answer, Question }

/// <summary>
/// Everything Windfall has to say, in one place: a capsule that is there while something goes on and gone when nothing does. It grows
/// into an answer or a question and back. A question is answered by a click, or by saying yes or no when nothing serious can come of it. The window never takes the
/// keyboard, so an Enter the user was typing, or one Windfall sends itself, cannot answer it.
/// </summary>
public partial class CapsuleWindow : Window
{
    private const double WidestLine = 360;
    private static readonly TimeSpan AnswerWithin = TimeSpan.FromSeconds(60);

    // Long enough to see the question before the button under the pointer starts to work.
    private static readonly TimeSpan ReadFirst = TimeSpan.FromMilliseconds(600);

    private readonly DispatcherTimer _later = new();
    private readonly DispatcherTimer _asking = new() { Interval = TimeSpan.FromMilliseconds(200) };
    private (Face Face, string Text) _behind = (Face.Rest, "");
    private (string? Title, string Body, TimeSpan AtLeast, (string Label, Action Do)? Help, object? Topic)? _unread;
    // What is said while the work goes on stays below what is being done until it has been read, whatever is done meanwhile.
    private string _remark = "", _remarkOn = "";
    private readonly DispatcherTimer _remarked = new();
    // Whose turn it is with what is being worked on, and whether that is told just now.
    private (Turn Turn, object? Request) _whose;
    private bool _isTurnTold;
    private string? _heardTurn;
    private (string Label, Action Do)? _help;
    private IReadOnlyList<string>? _tries;
    private (string Label, Action Do)? _all;
    private string _yes = "";
    private string _cancel = "Cancel";
    private string _cancelIn = "Cancels itself in {0} s";
    private string? _code;
    private bool _serious;
    private string? _aloud;
    private TaskCompletionSource<bool>? _question;
    // The open question and what its button says, for the thread that hears the user.
    private volatile Tuple<Task<bool>, string, SaidNumber?>? _open;
    private int? _lastNumber;
    private DateTime _askedAt, _opened;
    private string _reason = "";
    private Point? _spot;
    private bool _pointerOver, _placing, _leaving;
    private Grip? _grip;

    // What is behind is looked at again now and then, for it can change while the capsule is there.
    private readonly DispatcherTimer _looking = new();
    private BitmapSource? _behindIt;
    private Size _becomes;
    private bool _isLooking;

    private nint _handle;
    public nint Handle => _handle;
    private volatile bool _isAside;
    // Whoever had it stand aside can have given up meanwhile. Its buttons have to work again all the same.
    private readonly DispatcherTimer _comingBack = new() { Interval = TimeSpan.FromSeconds(2) };
    // The page in the background as it is now, and the one that the question is about.
    private WebView? _live, _about;
    private WebView? _page;

    /// <summary>Where the pointer took hold and where the window was then, in the pixels of the screen.</summary>
    private sealed record Grip(int X, int Y, int Left, int Top) { public bool Moved { get; set; } }

    public CapsuleWindow()
    {
        InitializeComponent();
        Look.Dress(this);
        Look.StayOutOfTheWay(this);
        SourceInitialized += (_, _) => _handle = new WindowInteropHelper(this).Handle;
        _later.Tick += (_, _) => { if (!_pointerOver) { _later.Stop(); Settle(); } };
        _asking.Tick += (_, _) => OnAsking();
        _looking.Tick += (_, _) => LookThrough();
        _comingBack.Tick += (_, _) => StandBack();
        _remarked.Tick += (_, _) =>
        {
            ForgetRemark();
            if (Face == Face.Working) Draw(Face.Working, TextNow, "");
        };
        IsVisibleChanged += (_, _) => { if (IsVisible) _looking.Start(); else { _looking.Stop(); _behindIt = null; } };
        DpiChanged += (_, _) => { if (!_placing) Dispatcher.BeginInvoke(() => { if (_grip is null) PutInPlace(); else Cut(); }); };
        // It lasts as long as Windfall does. Somebody who closes it means what is in it.
        Closing += (_, e) =>
        {
            e.Cancel = true;
            Deny();
            Dismiss();
        };
    }

    public Face Face { get; private set; } = Face.Rest;

    /// <summary>How long something to read has been up. Null when nothing is.</summary>
    public TimeSpan? UpFor => Face is Face.Answer or Face.Guide ? TimeSpan.FromMilliseconds(Environment.TickCount64 - _upSinceMs) : null;

    private long _upSinceMs;
    private object? _topic, _closed;

    /// <summary>What the answer is about that is on the screen, or that comes back to it when a question has been answered.</summary>
    public object? Topic => Face == Face.Answer ? _topic : _unread?.Topic;

    /// <summary>True when somebody has closed the answer about this. One that goes away by itself has not been closed.</summary>
    public bool IsClosed(object topic) => ReferenceEquals(_closed, topic);

    /// <summary>Lets the mouse through to what the capsule covers, for as long as it takes Windfall to press it. Never while the user is asked something.</summary>
    /// <returns>True when it was in the way and no longer is.</returns>
    public bool StandAside(nint inTheWay) => inTheWay == _handle && !_isAside && OnItsOwnThread(() =>
    {
        if (_isAside || _question is not null) return false;
        LetThrough(true);
        _isAside = true;
        _comingBack.Start();
        return true;
    });

    /// <summary>The same for a place in the shadow around it.</summary>
    public bool StandAsideAt(int x, int y) => SeenOnScreen is { } seen && x >= seen.X && x < seen.Right && y >= seen.Y && y < seen.Bottom && StandAside(_handle);

    /// <summary>The capsule with its shadow, on the screen. Asked of Windows, since whoever wants to know is on another thread.</summary>
    internal ScreenRect? SeenOnScreen => _handle != 0 && NativeMethods.IsWindowVisible(_handle) && NativeMethods.GetWindowRect(_handle, out var all) && NativeMethods.GetWindowRgnBox(_handle, out var seen) != 0
        ? new ScreenRect(all.Left + seen.Left, all.Top + seen.Top, seen.Right - seen.Left, seen.Bottom - seen.Top) : null;

    public void StandBack()
    {
        if (!_isAside) return;
        OnItsOwnThread(() =>
        {
            _comingBack.Stop();
            if (_isAside) LetThrough(false);
            _isAside = false;
            return true;
        });
    }

    /// <summary>A question comes up on the thread of the window. Were this done on another at the same moment, its buttons could be left where nobody can press them.</summary>
    private bool OnItsOwnThread(Func<bool> act)
    {
        if (Dispatcher.CheckAccess()) return act();
        try { return Dispatcher.Invoke(act, DispatcherPriority.Send, CancellationToken.None, TimeSpan.FromMilliseconds(500)); }
        // It is busy, or closing.
        catch (Exception ex) when (ex is TimeoutException or OperationCanceledException) { return false; }
    }

    private void LetThrough(bool on)
    {
        var style = NativeMethods.GetWindowLong(_handle, NativeMethods.GWL_EXSTYLE);
        NativeMethods.SetWindowLong(_handle, NativeMethods.GWL_EXSTYLE, on ? style | NativeMethods.WS_EX_TRANSPARENT : style & ~NativeMethods.WS_EX_TRANSPARENT);
    }

    /// <summary>Shows a red accent/border cue while in Full Live mode so users can distinguish it at a glance from Ask mode.</summary>
    public bool IsFullLive
    {
        get => Mark.IsFullLive;
        set
        {
            if (Mark.IsFullLive == value) return;
            Mark.IsFullLive = value;
            ApplyModeBorder();
        }
    }

    private void ApplyModeBorder() => Surface.SetResourceReference(Border.BorderBrushProperty, Mark.IsFullLive ? "FullLiveEdge" : "Edge");

    /// <summary>Whether Windfall is listening, so that the capsule knows what to go back to.</summary>
    public Func<bool>? IsAwake { get; set; }

    /// <summary>Whether everything is stopped until the user says otherwise. "Resume" then stays where it is, whatever else there is to say.</summary>
    public Func<bool>? IsStopped { get; set; }

    /// <summary>What is being worked on, or null. Work that goes on has its Stop button on the screen, whatever came and went on top of it.</summary>
    public Func<string?>? WorkingOn { get; set; }

    /// <summary>The request that is being worked on, or null. Two can be about the same words.</summary>
    public Func<object?>? Request { get; set; }

    /// <summary>Whether something is being done on the screen just now, whoever it is for.</summary>
    public Func<bool>? IsScreenUsed { get; set; }

    /// <summary>What is being made in the background, or null. The leaf stays for as long as that takes, for otherwise nobody could tell whether anything is going on.</summary>
    public Func<string?>? MakingMeanwhile { get; set; }

    /// <summary>What they press to write instead of speaking, for the button that does the same.</summary>
    public string TypeHint { set => Type.ToolTip = value; }

    /// <summary>How much of its place it takes up, with a little air. Nothing when only the leaf is there.</summary>
    public double Taken => IsVisible && !_leaving && Face != Face.Rest ? _becomes.Height + 6 : 0;

    /// <summary>Keeps the leaf on the screen when nothing is going on.</summary>
    public bool StaysOnScreen { get; set; }

    /// <summary>Where the user has put the capsule, as a share of the screen across and down. Null is the top centre.</summary>
    public Point? Spot { get => _spot; set { _spot = value; if (IsVisible) PutInPlace(); } }

    public event Action? StopClicked;
    public event Action? ResumeClicked;
    public event Action? LeafClicked;
    /// <summary>They would rather write than speak, or answer in writing what is on the screen.</summary>
    public event Action? TypeClicked;

    /// <summary>One of the things that were offered to try, as it would have been said.</summary>
    public event Action<string>? Tried;

    /// <summary>A link in an answer was pressed.</summary>
    public event Action<Uri>? LinkClicked;

    /// <summary>Whether somebody who is new here has something to choose from just now. It is not covered by what can wait.</summary>
    public bool IsOffering => Face == Face.Notice && _tries is not null;
    /// <summary>It takes up more or less room than it did.</summary>
    public event Action? Sized;
    /// <summary>They closed it, and what it showed.</summary>
    public event Action<Face>? Dismissed;
    public event Action<Point>? Moved;

    public void Hear(float level) { if (Face is Face.Listening or Face.Hearing) Mark.Level = level; }

    private bool CanBeHelped(Face face) => face is Face.Trouble or Face.Done or Face.Notice or Face.Guide or Face.Paused && _help is not null;

    /// <summary>Whether they are offered to have Windfall go on with what they stopped by taking over.</summary>
    public bool OffersToGoOn => Face == Face.Paused && CanBeHelped(Face);

    /// <summary>The button that begins one that waits for its turn.</summary>
    public const string ToBegin = "Begin";

    /// <summary>Whether there is room to say that a job goes on. What was offered about those in line is out of date then, and gives way. Anything else is left until they have read it.</summary>
    public bool HasRoomForWork => Face is Face.Rest or Face.Listening || (Face == Face.Notice && _help is { Label: ToBegin });

    /// <param name="lead">Comes before the text and matters less, such as how far one has come.</param>
    /// <param name="help">A button that takes care of the trouble, or takes back what was done.</param>
    /// <param name="tries">What to begin with, for somebody who is new here. Each is done when it is pressed.</param>
    /// <param name="turn">Whose turn it is on the computer from now on. Null when that is as it was, and unknown when it is not to be told until there is something new to say of it.</param>
    public void Say(Face face, string text = "", TimeSpan? stay = null, string lead = "", (string Label, Action Do)? help = null, IReadOnlyList<string>? tries = null, Turn? turn = null)
    {
        KeepTurn(turn);
        if (_question is not null) { _behind = (face, text); return; }
        if (face != Face.Stopped && IsStopped?.Invoke() == true) return;
        // An answer stays until it has been read, or until there is something new to say.
        if (Face is Face.Answer or Face.Guide && _later.IsEnabled && help is null && face is Face.Rest or Face.Listening or Face.Done) return;
        // And so does the button that has it go on.
        if (OffersToGoOn && _later.IsEnabled && face == Face.Rest) return;
        (_help, _tries) = (help, tries);
        // Trouble that can be helped, and what can be taken back, is a card: what it is, and below it what can be done.
        var end = help is null ? -1 : text.IndexOf(". ", StringComparison.Ordinal);
        // The work is over, or something is said that matters more.
        if (face is not (Face.Working or Face.Hearing or Face.Listening) || WorkingOn?.Invoke() != _remarkOn) ForgetRemark();
        if (end < 0) Draw(face, text, face == Face.Working ? _remark : "", lead);
        else Draw(face, text[..end], text[(end + 2)..], lead);
        if (help is not null) stay ??= TimeSpan.FromSeconds(20);
        StayFor(stay ?? face switch
        {
            Face.Done => TimeSpan.FromSeconds(2.5),
            Face.Paused => TimeSpan.FromSeconds(4),
            Face.Notice or Face.Trouble => TimeSpan.FromSeconds(Math.Clamp(3 + text.Length / 14.0, 4, 12)),
            // An assistant in a program of its own may never say that it is done. Nobody should have to look at that for ever. Of what Windfall works on itself it knows when it is over.
            Face.Working => WorkingOn?.Invoke() is null ? TimeSpan.FromMinutes(3) : null,
            Face.Guide => TimeSpan.FromSeconds(90),
            _ => null
        });
    }

    /// <summary>
    /// Tells what is being done now, for as long as it is work that is shown. A stop, an answer, a guide and what they dictate have something else to say, and that is not to be
    /// covered by something that was on its way.
    /// </summary>
    /// <param name="what">Empty when only whose turn it is has something new to it.</param>
    /// <param name="turn">Unknown when they may not go on using the computer meanwhile. That Windfall uses their screen holds all the same.</param>
    public void GoOnWith(string what, Turn? turn)
    {
        if (turn == Turn.Unknown && _whose.Turn == Turn.Windfalls) turn = null;
        if (_question is not null && what.Length == 0) KeepTurn(turn);
        else if (Face == Face.Working || _question is not null) Say(Face.Working, what.Length > 0 ? what : TextNow, turn: turn);
    }

    /// <summary>It acts for half a second and thinks for three. The line about it must not come and go with that, so it stays with the request it was said about.</summary>
    private void KeepTurn(Turn? turn)
    {
        var request = Request?.Invoke();
        if (request is null || !ReferenceEquals(request, _whose.Request)) (_whose, _isTurnTold) = ((Turn.Unknown, request), true);
        if (request is not null && _whose.Turn == Turn.Unknown) _heardTurn = null;
        if (turn > _whose.Turn) _whose.Turn = turn.Value;
        if (turn is { } now) _isTurnTold = now != Turn.Unknown;
    }

    /// <summary>They have been told that they can go on using the computer, and now the screen is needed all the same.</summary>
    /// <returns>True when they had been told so.</returns>
    public bool AsksForTheScreen()
    {
        if (TurnInWords is null || _whose.Turn != Turn.Theirs) return false;
        GoOnWith("", Turn.Windfalls);
        return true;
    }

    /// <summary>What was said of whose turn it is does not hold any more, such as when Windfall is set to do nothing from now on.</summary>
    public void ForgetTurn()
    {
        var wasTold = TurnInWords is not null;
        (_whose, _heardTurn) = (default, null);
        if (wasTold) Draw(Face.Working, TextNow, _remark);
    }

    private string? TurnInWords => Face != Face.Working || !_isTurnTold ? null : _whose.Turn switch
    {
        Turn.Windfalls => "Using your screen. Hands off for a moment.",
        // A quick command or what they dictate can use the screen meanwhile.
        Turn.Theirs when IsScreenUsed?.Invoke() != true => "Working in the background. Keep using your computer.",
        _ => null
    };

    /// <summary>Something said while the work goes on. The work, with its Stop button, stays in the first line.</summary>
    /// <param name="work">What it was said about. That can be over by now, and something else begun.</param>
    public void Remark(string text, string work)
    {
        if (IsStopped?.Invoke() == true || WorkingOn?.Invoke() != work) return;
        (_remark, _remarkOn) = (text.Trim(), work);
        _remarked.Stop();
        _remarked.Interval = ReadingTime(_remark);
        _remarked.Start();
        if (_question is null) Say(Face.Working, Face == Face.Working ? TextNow : work);
    }

    private void ForgetRemark()
    {
        _remarked.Stop();
        _remark = "";
    }

    private static TimeSpan ReadingTime(string text) => TimeSpan.FromSeconds(Math.Min(60, 4 + text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries).Length * 0.3));

    /// <param name="help">A button for what can be done with it, such as opening what it is about.</param>
    /// <param name="topic">What to know it by afterwards (<see cref="Topic"/>).</param>
    /// <param name="mayReply">Whether there is a button for answering it in writing.</param>
    public void Answer(string? title, string body, TimeSpan atLeast, (string Label, Action Do)? help = null, object? topic = null, bool mayReply = false)
    {
        if (IsStopped?.Invoke() == true) return;
        ForgetRemark();
        _whose = default;
        // It stays while they write.
        if (mayReply) help ??= (InWriting, () => TypeClicked?.Invoke());
        if (_question is not null) { _unread = (title, body, atLeast, help, topic); return; }
        (_help, _topic) = (help, topic);
        Draw(Face.Answer, string.IsNullOrWhiteSpace(title) ? "Windfall" : title.Trim(), body.Trim());
        // Links are to be chosen among, and not only read.
        StayFor(TimeSpan.FromSeconds(Math.Min(60, Math.Max(ReadingTime(AnswerLinks.Read(body)).TotalSeconds, Math.Max(atLeast.TotalSeconds, AnswerLinks.Has(body) ? 40 : 0)))));
    }

    /// <summary>Asks, and waits for an answer. Esc, a minute without one, or a newer question is a no.</summary>
    /// <param name="yes">What the button that goes ahead says, which is what it does.</param>
    /// <param name="serious">True when it cannot be undone or costs money.</param>
    /// <param name="code">A command, a file or an address, shown exactly as it is.</param>
    /// <param name="about">The page in the background that it is about, which then has to be seen.</param>
    /// <param name="aloud">What the user can say instead of pressing the button, when they can be heard.</param>
    /// <param name="spell">How numbers are said in the languages they may answer in. What is serious takes a click, or a yes with the number that stands beside it.</param>
    /// <param name="all">A button for saying yes to the rest of the same thing too, and what is to be done before that yes is given.</param>
    public Task<bool> AskAsync(string question, string reason, string yes = "Go ahead", bool serious = false, string? code = null, WebView? about = null, string cancel = "Cancel", string? cancelIn = null, string? aloud = null, (string Label, Action Do)? all = null, IReadOnlyList<Func<int, string?>>? spell = null)
    {
        // Stopped is stopped, and "Resume" stays where it is.
        if (IsStopped?.Invoke() == true) return Task.FromResult(false);
        // An answer the question comes in the way of is shown again afterwards.
        var unread = Face == Face.Answer ? (TextNow, BodyText, TimeSpan.Zero, _help, _topic) : _unread;
        _unread = null;
        Deny();
        _unread = unread;
        _behind = (Face is Face.Answer or Face.Guide ? Face.Rest : Face, TextNow);
        _question = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        StandBack();
        (_reason, _yes, _cancel, _cancelIn, _serious, _code, _about) = (reason, yes, string.IsNullOrWhiteSpace(cancel) ? "Cancel" : cancel, string.IsNullOrWhiteSpace(cancelIn) ? "Cancels itself in {0} s" : cancelIn, serious, code, about);
        var number = serious && aloud is not null && spell is not null ? new SaidNumber(spell, $"{question} {reason} {code} {yes}", _lastNumber) : null;
        if (number is not null) _lastNumber = number.Number;
        _aloud = !serious ? aloud : number is null ? null : $"{aloud}, {number.Number}";
        _all = all;
        _open = Tuple.Create(_question.Task, yes, number);
        _ending = null;
        _askedAt = _opened = DateTime.UtcNow;
        _later.Stop();
        Draw(Face.Question, question, reason);
        Second.IsEnabled = ForAll.IsEnabled = false;
        // The pause is for reading, so it starts when the question can be seen and not while it is being drawn.
        Dispatcher.BeginInvoke(() => { _askedAt = DateTime.UtcNow; if (_question is null) return; _asking.Start(); OnAsking(); }, DispatcherPriority.ContextIdle);
        return _question.Task;
    }

    /// <summary>Whether the page in the background is only a small picture beside the words. The user decides, and it stays that way: it must not cover what they are doing.</summary>
    public bool IsPageFolded { get; set; } = true;

    public event Action<bool>? PageFolded;

    /// <summary>Shows the page that Windfall is using where the user cannot see it, or takes it away.</summary>
    public void ShowPage(WebView? page)
    {
        // One that comes when the work is over has nothing to do with what is next.
        _live = Face is Face.Working or Face.Question or Face.Notice or Face.Hearing ? page : null;
        // What a question shows is what it was about when it was asked.
        if (Face == Face.Working) PlacePage();
    }

    private void OnFold(object sender, RoutedEventArgs e)
    {
        IsPageFolded = !IsPageFolded;
        PlacePage();
        PageFolded?.Invoke(IsPageFolded);
    }

    private void PlacePage()
    {
        // What is over is over.
        if (Face is not (Face.Working or Face.Question or Face.Notice or Face.Hearing)) _live = null;
        var asks = Face == Face.Question;
        // A question about something else has nothing to do with the page.
        _page = asks ? _about : _live;
        var isThere = _page is not null && (asks || Face == Face.Working);
        var isOpen = isThere && (asks || !IsPageFolded);
        var picture = isThere ? Picture(_page!.Picture, isOpen ? 0 : 120) : null;
        (isThere, isOpen) = (isThere && picture is not null, isOpen && picture is not null);

        Fold.Visibility = isThere && !asks ? Visibility.Visible : Visibility.Collapsed;
        FoldShape.RenderTransform = new ScaleTransform(1, isOpen ? 1 : -1);
        Small.Visibility = isOpen ? Visibility.Collapsed : Visibility.Visible;
        Small.Background = isThere && !isOpen ? new ImageBrush(picture) { Stretch = Stretch.UniformToFill, AlignmentY = AlignmentY.Top } : null;
        Fold.ToolTip = isOpen ? "Make the page small" : "Show the page";
        AutomationProperties.SetName(Fold, isOpen ? "Make the page small" : "Show the page");

        PagePlace.Visibility = isOpen ? Visibility.Visible : Visibility.Collapsed;
        PageFoot.Visibility = asks ? Visibility.Collapsed : Visibility.Visible;
        PageIs.Visibility = isOpen && asks ? Visibility.Visible : Visibility.Collapsed;
        if (Face == Face.Working)
        {
            Inside.Width = isOpen ? Inside.MaxWidth : double.NaN;
            // In line with the page below it.
            Trail.Margin = new Thickness(0, 5, isOpen ? 10 : 5, 5);
        }
        if (!isOpen) { Page.Background = null; PageMark.Children.Clear(); return; }

        // As far from the edge on every side, with corners that follow the ones around it.
        PagePlace.Margin = asks ? new Thickness(14, 12, 14, 0) : new Thickness(10, 3, 10, 9);
        PageNote.Text = _page!.Site;
        var width = Inside.MaxWidth - PagePlace.Margin.Left - PagePlace.Margin.Right;
        Page.Height = Math.Min(asks ? 270 : 260, width * picture!.PixelHeight / Math.Max(1, picture.PixelWidth));
        Page.Background = new ImageBrush(picture) { Stretch = Stretch.Fill };
        PointOut(width - 2, Page.Height - 2);
    }

    /// <summary>A ring around what will be pressed, with the rest a little darker, and a shadow where the page goes on above.</summary>
    private void PointOut(double width, double height)
    {
        PageMark.Children.Clear();
        if (_page!.IsCut && Face == Face.Question) PageMark.Children.Add(new Border { Width = width, Height = 8, CornerRadius = new CornerRadius(9, 9, 0, 0), Background = GoesOnAbove });
        if (_page.Mark is not [var left, var top, var across, var down]) return;
        var ring = new Rect(left * width - 3, top * height - 3, across * width + 6, down * height + 6);
        var round = Math.Min(Math.Max(_page.Round * down * height + 3, 5), ring.Height / 2);
        var others = new System.Windows.Shapes.Path
        {
            Data = new CombinedGeometry(GeometryCombineMode.Exclude, new RectangleGeometry(new Rect(0, 0, width, height), 9, 9), new RectangleGeometry(ring, round, round)),
            Fill = Brushes.Black, Opacity = 0.05
        };
        PageMark.Children.Add(others);
        // The page can have any colour, and so can the button. White inside of black is seen on all of them.
        foreach (var (colour, outside) in new[] { (Brushes.White, 0.0), (Brushes.Black, 2.0) })
        {
            var around = new System.Windows.Shapes.Rectangle { Width = ring.Width + 2 * outside, Height = ring.Height + 2 * outside, RadiusX = round + outside, RadiusY = round + outside, StrokeThickness = 2, Stroke = colour };
            Canvas.SetLeft(around, ring.X - outside);
            Canvas.SetTop(around, ring.Y - outside);
            PageMark.Children.Add(around);
        }
    }

    private static readonly LinearGradientBrush GoesOnAbove = new(System.Windows.Media.Color.FromArgb(30, 0, 0, 0), Colors.Transparent, 90);

    /// <param name="width">How many pixels of it are needed, or 0 for all.</param>
    private static BitmapImage? Picture(byte[] jpeg, int width)
    {
        var picture = new BitmapImage();
        try
        {
            picture.BeginInit();
            picture.CacheOption = BitmapCacheOption.OnLoad;
            picture.DecodePixelWidth = width;
            picture.StreamSource = new System.IO.MemoryStream(jpeg);
            picture.EndInit();
        }
        catch (Exception ex) when (ex is NotSupportedException or System.IO.IOException or ArgumentException) { return null; }
        picture.Freeze();
        return picture;
    }

    /// <summary>Whether what the user said is an answer to the open question. Can be called from any thread.</summary>
    /// <param name="begun">When (UTC) they began to say it. What was begun before the question could be read is not about it.</param>
    /// <param name="languages">The languages they can have said it in, or null for all of them.</param>
    public bool Hear(string said, DateTime begun, IEnumerable<string>? languages = null)
    {
        if (_open is not (var question, var button, var number)) return false;
        // Another number than the one beside the question was heard wrong, or said by somebody who does not see it. It is no new request either.
        var numbered = number?.In(said, button, languages);
        var yes = numbered is { } told ? told.Yes : YesOrNo.Read(said, button, languages);
        if (numbered is null && yes is null) return false;
        Dispatcher.BeginInvoke(() =>
        {
            if (_question?.Task != question) return;
            if (yes == false) Reply(false);
            else if (yes == true && (!_serious || (numbered is { } with && with.Number == number!.Number)) && Second.IsEnabled && begun > _askedAt) Reply(true);
            // It was heard, and this one takes a click or the number: the button says so.
            else Second.BeginAnimation(OpacityProperty, new DoubleAnimation(0.3, 1, TimeSpan.FromMilliseconds(260)) { RepeatBehavior = new RepeatBehavior(3), FillBehavior = FillBehavior.Stop });
        });
        return true;
    }

    /// <summary>Closes the question with a no. Safe to call at any time.</summary>
    public void Deny() => Reply(false);

    /// <summary>Closes that question with a no, and leaves alone one that has come after it.</summary>
    public void Deny(Task<bool> question) { if (_question?.Task == question) Reply(false); }

    private void ReplyForAll()
    {
        if (_question is null || _all is not { } all) return;
        all.Do();
        Reply(true);
    }

    private void Reply(bool yes)
    {
        if (_question is not { } question) return;
        (_question, _about, _places, _open) = (null, null, null, null);
        _asking.Stop();
        question.TrySetResult(yes);
        var (face, text) = _behind;
        Face = Face.Rest;
        if (yes) Say(Face.Working, face == Face.Working ? text : WorkingOn?.Invoke() ?? "Working");
        else if (face is Face.Stopped or Face.Paused) Say(face, text);
        else Settle();
        if (_unread is not { } unread) return;
        _unread = null;
        // After a yes there is work going on, and its Stop button matters more.
        if (!yes && face is not (Face.Stopped or Face.Paused)) Answer(unread.Title, unread.Body, unread.AtLeast, unread.Help, unread.Topic);
    }

    private enum Part { None, Card, No, Yes, All }

    // Where the open question is, for the thread that sees the mouse before any other program does. A yes that can not be given yet is not there.
    private sealed record Places(Task<bool> Question, ScreenRect Card, ScreenRect Yes, ScreenRect All, ScreenRect No, bool IsOverMenu)
    {
        public Part At(int x, int y) => Yes.Contains(x, y) ? Part.Yes : All.Contains(x, y) ? Part.All : No.Contains(x, y) ? Part.No : IsOverMenu && Card.Contains(x, y) ? Part.Card : Part.None;
    }

    private sealed record Pressed(Task<bool> Question, Part Part);

    private volatile Places? _places;
    private Pressed? _pressed;

    /// <summary>
    /// Whether a press of the mouse is meant for the question. A program with a menu open hears of every press, on whatever window it is, and takes one on the question for
    /// one on the line of the menu that lies below it. So nobody else gets to hear of it, and the menu that the question is about stays open.
    /// </summary>
    public bool TakesPress(int x, int y)
    {
        // Something can have come over it since it was measured, or it was dragged away.
        if (_places is not { } places || places.At(x, y) is var part && part == Part.None || !IsInFront(x, y)) return false;
        Interlocked.Exchange(ref _pressed, new Pressed(places.Question, part));
        return true;
    }

    /// <summary>Such a press was let go here. It only counts for the question it was meant for, and on the button it began on.</summary>
    public void Press(int x, int y) => Dispatcher.BeginInvoke(() =>
    {
        if (Interlocked.Exchange(ref _pressed, null) is not { } pressed || _question?.Task != pressed.Question) return;
        if (pressed.Part == Part.No && PlaceOf(First).Contains(x, y)) Deny();
        else if (pressed.Part == Part.Yes && Second.IsEnabled && PlaceOf(Second).Contains(x, y)) Reply(true);
        else if (pressed.Part == Part.All && ForAll.IsEnabled && PlaceOf(ForAll).Contains(x, y)) ReplyForAll();
    });

    private static ScreenRect PlaceOf(FrameworkElement part)
    {
        if (!part.IsVisible) return default;
        var (from, to) = (part.PointToScreen(new Point(0, 0)), part.PointToScreen(new Point(part.ActualWidth, part.ActualHeight)));
        return new ScreenRect((int)from.X, (int)from.Y, (int)(to.X - from.X), (int)(to.Y - from.Y));
    }

    private bool IsInFront(int x, int y) =>
        NativeMethods.WindowFromPoint(new NativeMethods.POINT { X = x, Y = y }) is var there && (there == nint.Zero || NativeMethods.GetAncestor(there, NativeMethods.GA_ROOT) == _handle);

    /// <summary>Puts the question in front of what lies over its buttons, such as a menu that was open when it came.</summary>
    /// <returns>True when something did.</returns>
    private bool CameToTheFront()
    {
        if (!IsCovered(PlaceOf(Second)) && !IsCovered(PlaceOf(ForAll)) && !IsCovered(PlaceOf(First))) return false;
        NativeMethods.SetWindowPos(_handle, -1, 0, 0, 0, 0, NativeMethods.SWP_NOSIZE | NativeMethods.SWP_NOMOVE | NativeMethods.SWP_NOACTIVATE);
        return true;

        // Its middle, and a little inside each corner.
        bool IsCovered(ScreenRect b) => !b.IsEmpty && !(IsInFront(b.CenterX, b.CenterY) && IsInFront(b.X + 8, b.Y + 8) && IsInFront(b.Right - 8, b.Y + 8) && IsInFront(b.X + 8, b.Bottom - 8) && IsInFront(b.Right - 8, b.Bottom - 8));
    }

    private void OnAsking()
    {
        // A question nobody can see is not one anybody can have said yes to.
        if (!IsVisible || _leaving || Whole.Opacity < 0.9 || SecureScreen.IsShown || CameToTheFront()) _askedAt = DateTime.UtcNow;
        if (_askedAt - _opened > AnswerWithin) { Deny(); return; }
        var open = DateTime.UtcNow - _askedAt;
        Second.IsEnabled = ForAll.IsEnabled = open >= ReadFirst;
        var left = AnswerWithin - open;
        if (left <= TimeSpan.Zero) { Deny(); return; }
        var card = PlaceOf(Surface);
        _places = _question is { } asked ? new Places(asked.Task, card, Second.IsEnabled ? PlaceOf(Second) : default, Second.IsEnabled ? PlaceOf(ForAll) : default, PlaceOf(First), LiveElementReader.HasMenuOver(NativeMethods.GetForegroundWindow(), card)) : null;
        var ending = left.TotalSeconds < 15 ? string.Format(CultureInfo.InvariantCulture, _cancelIn, Math.Ceiling(left.TotalSeconds)) : null;
        if (ending == _ending) return;
        _ending = ending;
        Write(_reason, ending);
        BodyPlace.Visibility = Body.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private string? _ending;

    internal string TextNow => string.Concat(Words.Inlines.OfType<Run>().Select(r => r.Text));

    /// <summary>Takes away an answer or a guide. Nothing happens to a question.</summary>
    public void Dismiss()
    {
        if (Face is not (Face.Answer or Face.Guide or Face.Notice or Face.Trouble or Face.Done) && !CanBeHelped(Face)) return;
        if (Face == Face.Answer) _closed = _topic;
        _later.Stop();
        Settle();
    }

    private void Settle()
    {
        Face = Face.Rest;
        if (WorkingOn?.Invoke() is { } work) Say(Face.Working, work);
        else Say(IsAwake?.Invoke() == true ? Face.Listening : Face.Rest);
    }

    private void StayFor(TimeSpan? time)
    {
        _later.Stop();
        if (time is not { } t) return;
        _later.Interval = t;
        _later.Start();
    }

    private void Draw(Face face, string text, string body, string lead = "")
    {
        if (face is Face.Answer or Face.Guide) _upSinceMs = Environment.TickCount64;
        // Something new to say while the last thing is fading away has to bring the capsule back, not fade with it.
        var appearing = _leaving || Whole.Opacity < 0.05 || !IsVisible;
        Face = face;
        var meanwhile = face == Face.Rest ? MakingMeanwhile?.Invoke() : null;
        Surface.ToolTip = meanwhile is null ? null : $"Working on “{meanwhile}”";
        if (face == Face.Rest && !StaysOnScreen && meanwhile is null) { _live = null; Leave(); return; }
        // The leaf that is always there must not cost anything worth mentioning.
        _looking.Interval = TimeSpan.FromMilliseconds(face == Face.Rest ? 3000 : 500);

        var isCard = face is Face.Answer or Face.Question || (face != Face.Guide && CanBeHelped(face));
        var wraps = isCard || face is Face.Notice or Face.Trouble or Face.Guide or Face.Stopped or Face.Done;
        Inside.Width = isCard ? Inside.MaxWidth : double.NaN;

        var shown = face switch
        {
            Face.Rest => "",
            Face.Listening when text.Length == 0 => "Listening",
            Face.Stopped when text.Length == 0 => "Stopped",
            Face.Hearing => Tail(text, WidestLine, WidthOf),
            _ => text
        };
        Words.Inlines.Clear();
        if (lead.Length > 0)
        {
            var quiet = new Run($"{lead}   ") { FontWeight = FontWeights.Normal };
            quiet.SetResourceReference(TextElement.ForegroundProperty, "Soft");
            Words.Inlines.Add(quiet);
        }
        Words.Inlines.Add(new Run(shown));
        // What was said first fades away at the edge.
        Words.OpacityMask = face == Face.Hearing && shown.Length < text.Length ? Fading : null;
        Words.Visibility = face == Face.Rest ? Visibility.Collapsed : Visibility.Visible;
        Words.TextWrapping = wraps ? TextWrapping.Wrap : TextWrapping.NoWrap;
        Words.FontWeight = isCard || face is Face.Working or Face.Done or Face.Guide ? FontWeights.SemiBold : FontWeights.Normal;
        Words.FontSize = isCard && face != Face.Answer ? 14 : 13;
        // Over an answer stands what was asked, and that the user knows already.
        Words.SetResourceReference(TextBlock.ForegroundProperty, face == Face.Answer ? "Soft" : "Ink");

        Write(body);
        BodyPlace.Visibility = (isCard || face == Face.Working) && Body.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        BodyPlace.ScrollToTop();

        Mark.Show(face switch
        {
            Face.Listening or Face.Hearing => Sign.Listening, Face.Working => Sign.Working, Face.Done => Sign.Check, Face.Question => _serious ? Sign.Serious : Sign.Careful, Face.Trouble => Sign.Wrong,
            Face.Paused or Face.Stopped => Sign.Paused, Face.Notice => Sign.QuietLeaf, _ => meanwhile is null ? Sign.Leaf : Sign.BusyLeaf
        });

        var trail = face == Face.Working ? "M1.2,0 H7.8 A1.2,1.2 0 0 1 9,1.2 V7.8 A1.2,1.2 0 0 1 7.8,9 H1.2 A1.2,1.2 0 0 1 0,7.8 V1.2 A1.2,1.2 0 0 1 1.2,0 Z"
            : face is Face.Answer or Face.Guide || CanBeHelped(face) ? "M0,0 L8,8 M8,0 L0,8" : null;
        Trail.Visibility = trail is null ? Visibility.Collapsed : Visibility.Visible;
        if (trail is not null) TrailShape.Data = Geometry.Parse(trail);
        // Only while nobody has said anything yet, and not when the words beside it say what to do.
        Type.Visibility = face == Face.Listening && text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        TrailShape.StrokeThickness = face == Face.Working ? 0 : 1.4;
        TrailShape.Opacity = face == Face.Working ? 1 : 0.65;
        // The one that stops something is a button to find in a hurry. The one that closes is only there for those who look for it.
        if (face == Face.Working) Trail.SetResourceReference(BackgroundProperty, "Firm");
        else Trail.Background = Brushes.Transparent;
        Trail.ToolTip = face == Face.Working ? "Stop" : "Close";
        AutomationProperties.SetName(Trail, face == Face.Working ? "Stop" : "Close");

        (First.Content, Second.Content) = face switch { Face.Question => (_cancel, (object?)_yes), Face.Answer => ("Copy", _help?.Label), Face.Stopped => (null, "Resume"), Face.Trouble or Face.Done or Face.Notice or Face.Guide or Face.Paused => (null, _help?.Label), _ => (null, null) };
        ForAll.Content = face == Face.Question ? _all?.Label : null;
        ForAll.Visibility = ForAll.Content is null ? Visibility.Collapsed : Visibility.Visible;
        First.Visibility = First.Content is null ? Visibility.Collapsed : Visibility.Visible;
        Second.Visibility = Second.Content is null ? Visibility.Collapsed : Visibility.Visible;
        Answers.Visibility = First.Content is null && Second.Content is null ? Visibility.Collapsed : Visibility.Visible;
        Second.IsEnabled = true;
        Place(face, isCard);
        PlacePage();
        ApplyModeBorder();

        if (appearing) Appear();
    }

    /// <summary>Cards have an even edge all around. A capsule of one line keeps everything in the middle of it.</summary>
    private void Place(Face face, bool isCard)
    {
        var asks = face == Face.Question;
        // A guide is read while looking at something else, so it stays small.
        var beside = face is Face.Stopped or Face.Guide;
        Mark.Margin = face == Face.Rest ? new Thickness(9) : isCard ? new Thickness(16, 15, 10, 0) : new Thickness(13, 9, 9, 9);
        Words.Margin = isCard ? new Thickness(0, 14, asks ? 16 : 10, 0) : new Thickness(0, 8, Trail.Visibility == Visibility.Visible || Type.Visibility == Visibility.Visible ? 10 : 16, 9);
        Words.VerticalAlignment = isCard ? VerticalAlignment.Top : VerticalAlignment.Center;
        Trail.Margin = isCard ? new Thickness(0, 10, 12, 0) : new Thickness(0, 5, 5, 5);
        // Below the work it stands close to the first line, and is the last thing there is.
        // A page can be shown under it as well, and the Stop button has to have room above both.
        BodyPlace.MaxHeight = face == Face.Working ? 120 : 400;
        BodyPlace.Margin = face == Face.Working ? new Thickness(0, -3, 16, 11) : new Thickness(0, asks ? 2 : 6, 16, 0);

        Grid.SetRow(Answers, beside ? 0 : 3);
        Grid.SetColumn(Answers, beside ? 2 : 0);
        Grid.SetColumnSpan(Answers, beside ? 1 : 3);
        Answers.VerticalAlignment = beside ? VerticalAlignment.Top : VerticalAlignment.Stretch;
        Answers.Margin = beside ? new Thickness(-2, 6, face == Face.Guide ? 36 : 6, 6) : new Thickness(14, 14, 14, 14);
        First.Margin = new Thickness(Second.Visibility == Visibility.Visible ? 8 : 0, 0, 0, 0);
        ForAll.Margin = new Thickness(8, 0, 0, 0);
        First.Height = Second.Height = ForAll.Height = beside ? 24 : 32;
        First.MinWidth = Second.MinWidth = ForAll.MinWidth = beside ? 0 : 92;
        First.Tag = Second.Tag = ForAll.Tag = new CornerRadius(beside ? 12 : 8);
        // The safe answer is the one that stands out. The other says what it does, and has to be chosen on purpose. What takes care of the trouble stands out too, but not what takes back something that went well.
        Paint(First, asks ? "Calm" : "Wash", asks ? "OnCalm" : "Ink", asks ? null : "Trim");
        if (asks) Paint(Second, _serious ? "WrongWash" : "AskWash", _serious ? "Wrong" : "Ask", _serious ? "WrongLine" : "AskLine");
        else if (isCard && face == Face.Trouble) Paint(Second, "Calm", "OnCalm");
        else Paint(Second, "Wash", "Ink", "Trim");
        // The same colour as the yes beside it, since it is one too.
        Paint(ForAll, _serious ? "WrongWash" : "AskWash", _serious ? "Wrong" : "Ask", _serious ? "WrongLine" : "AskLine");
    }

    private static void Paint(System.Windows.Controls.Button button, string back, string front, string? line = null)
    {
        button.SetResourceReference(BackgroundProperty, back);
        button.SetResourceReference(ForegroundProperty, front);
        button.BorderThickness = new Thickness(line is null ? 0 : 1);
        if (line is not null) button.SetResourceReference(BorderBrushProperty, line);
    }

    private static readonly LinearGradientBrush Fading = Fade();

    private static LinearGradientBrush Fade()
    {
        var fade = new LinearGradientBrush(Colors.Transparent, Colors.Black, new Point(6, 0), new Point(48, 0)) { MappingMode = BrushMappingMode.Absolute };
        fade.Freeze();
        return fade;
    }

    /// <summary>The text under the first line, with a little air between its paragraphs.</summary>
    internal string BodyText { get; private set; } = "";

    private void Write(string body, string? ending = null)
    {
        BodyText = body;
        Body.Children.Clear();
        // An answer is what the user is here for. Beside a question or a title, the rest is only for those who want to know more.
        var colour = Face == Face.Answer ? "Ink" : "Soft";
        var turn = TurnInWords;
        if (Face == Face.Rest) _heardTurn = null;
        AutomationProperties.SetHelpText(this, turn ?? "");
        if (turn is not null)
        {
            var line = new TextBlock { Text = turn, FontSize = 12, LineHeight = 17, TextWrapping = TextWrapping.Wrap };
            line.SetResourceReference(TextBlock.ForegroundProperty, "Soft");
            Body.Children.Add(line);
            // The capsule never has the keyboard, so somebody who cannot see it is told, once and when nothing else is being read.
            AutomationProperties.SetLiveSetting(line, AutomationLiveSetting.Polite);
            if (turn != _heardTurn && AutomationPeer.ListenerExists(AutomationEvents.LiveRegionChanged)) UIElementAutomationPeer.CreatePeerForElement(line).RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
            _heardTurn = turn;
        }
        foreach (var paragraph in body.ReplaceLineEndings("\n").Split("\n\n", StringSplitOptions.RemoveEmptyEntries))
        {
            Add(paragraph, colour);
            if (Body.Children.Count == 1 && IsOffering) AddTries();
        }
        if (Face == Face.Question && _code is { Length: > 0 } code)
        {
            var exact = new TextBlock { Text = code, TextWrapping = TextWrapping.Wrap, FontFamily = new System.Windows.Media.FontFamily("Cascadia Mono, Consolas"), FontSize = 12.5, LineHeight = 18 };
            exact.SetResourceReference(TextBlock.ForegroundProperty, "Ink");
            var box = new Border { Child = exact, CornerRadius = new CornerRadius(8), BorderThickness = new Thickness(1), Padding = new Thickness(10, 7, 10, 8), Margin = new Thickness(0, 9, 0, 0) };
            box.SetResourceReference(Border.BackgroundProperty, "Wash");
            box.SetResourceReference(Border.BorderBrushProperty, "Line");
            Body.Children.Add(box);
        }
        if (Face == Face.Question && _aloud is { } aloud)
        {
            var microphone = new Run("\uE720") { FontFamily = new System.Windows.Media.FontFamily("Segoe Fluent Icons, Segoe MDL2 Assets"), FontSize = 12 };
            var line = new TextBlock { FontSize = 13, LineHeight = 19, Margin = new Thickness(0, 9, 8, 0), Inlines = { microphone, new Run($"  “{aloud}”") } };
            line.SetResourceReference(TextBlock.ForegroundProperty, "Soft");
            Body.Children.Add(line);
        }
        if (ending is not null) Add(ending, "Soft");

        void AddTries()
        {
            foreach (var words in _tries!)
            {
                var one = new System.Windows.Controls.Button { Content = words, Style = (Style)FindResource("Try"), Margin = new Thickness(0, words == _tries[0] ? 12 : 6, 0, words == _tries[^1] ? 4 : 0) };
                one.Click += (_, _) => { Dismiss(); Tried?.Invoke(words); };
                Body.Children.Add(one);
            }
        }

        void Add(string text, string colour)
        {
            var block = new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = Face == Face.Answer ? 14 : 13, LineHeight = Face == Face.Answer ? 20 : 19, Margin = new Thickness(0, Body.Children.Count == 0 ? 0 : 9, 8, 0) };
            block.SetResourceReference(TextBlock.ForegroundProperty, colour);
            if (Face != Face.Answer) block.Text = text;
            else
                foreach (var (words, link) in AnswerLinks.Parts(text)) block.Inlines.Add(link is null ? new Run(words) : Pressable(words, link));
            Body.Children.Add(block);
        }

        Hyperlink Pressable(string words, Uri link)
        {
            // Where it goes can be seen before it is pressed: the name is what somebody else calls it.
            var pressable = new Hyperlink(new Run(words)) { Focusable = false, ToolTip = new TextBlock { Text = AnswerLinks.Where(link), TextWrapping = TextWrapping.Wrap, MaxWidth = 420 } };
            pressable.SetResourceReference(TextElement.ForegroundProperty, "Leaf");
            pressable.Click += (_, _) => LinkClicked?.Invoke(link);
            return pressable;
        }
    }

    /// <summary>The shadow is firmer in the dark.</summary>
    public void Shade() => (Far.Opacity, Near.Opacity) = Look.IsDark ? (0.34, 0.24) : (0.17, 0.1);

    private void Appear()
    {
        _leaving = false;
        Inside.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        Grow(Inside.DesiredSize, 0);
        Shade();
        if (!IsVisible) Show();
        PutInPlace();
        LookThrough(atOnce: true);
        Whole.BeginAnimation(OpacityProperty, Look.To(1, Look.Moves ? 83 : 0));
        if (Look.Moves) Slide.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimationUsingKeyFrames
        {
            KeyFrames =
            {
                new DiscreteDoubleKeyFrame(Whole.VerticalAlignment == VerticalAlignment.Bottom ? 10 : -10, TimeSpan.Zero),
                new SplineDoubleKeyFrame(0, TimeSpan.FromMilliseconds(250), new KeySpline(0, 0, 0, 1))
            }
        });
    }

    private void Leave()
    {
        if (!IsVisible || _leaving) return;
        _leaving = true;
        Sized?.Invoke();
        var fade = Look.To(0, Look.Moves ? 167 : 0);
        fade.Completed += (_, _) => { if (_leaving) { _leaving = false; Hide(); } };
        Whole.BeginAnimation(OpacityProperty, fade);
    }

    private void OnInsideSized(object sender, SizeChangedEventArgs e) => Grow(e.NewSize, Face is Face.Hearing ? 120 : 250);

    private void Grow(Size to, int ms)
    {
        // Two more for the line around it.
        var (width, height) = (to.Width + 2, Math.Max(38, to.Height + 2));
        _becomes = new Size(width, height);
        Sized?.Invoke();
        if (Whole.Opacity > 0.05) LookThrough();
        _turn++;
        if (!Look.Moves || ms == 0 || Whole.Opacity < 0.05 || double.IsNaN(Surface.Width))
        {
            Surface.BeginAnimation(WidthProperty, null);
            Surface.BeginAnimation(HeightProperty, null);
            (Surface.Width, Surface.Height) = (width, height);
            CutTo(_becomes);
            return;
        }
        // Room for both, until it has the size it is to have.
        CutTo(new Size(Math.Max(width, Surface.ActualWidth), Math.Max(height, Surface.ActualHeight)));
        var (growing, turn) = (Look.To(height, ms), _turn);
        growing.Completed += (_, _) => { if (turn == _turn) CutTo(_becomes); };
        Surface.BeginAnimation(WidthProperty, Look.To(width, ms));
        Surface.BeginAnimation(HeightProperty, growing);
    }

    private Size _shows;
    private ScreenRect? _cut;
    // Counts the changes of size, so that the end of one that was overtaken by the next changes nothing.
    private int _turn;

    /// <summary>
    /// Cuts the window down to what can be seen of it. The rest is as clear as glass and lets the mouse through, but whoever asks Windows what lies there is told of this
    /// window and not of the program behind it: then nobody knows what a press in the middle of the screen would press.
    /// </summary>
    private void CutTo(Size shows)
    {
        _shows = shows;
        Cut();
    }

    private void Cut()
    {
        if (_handle == 0 || _shows.IsEmpty || _shows.Width <= 0) return;
        var part = SeenPart(new Size(Width, Height), _shows, Whole.Margin, Whole.VerticalAlignment == VerticalAlignment.Bottom, VisualTreeHelper.GetDpi(this).PixelsPerDip);
        if (part == _cut) return;
        var outline = NativeMethods.CreateRectRgn(part.X, part.Y, part.X + part.Width, part.Y + part.Height);
        // Without an outline it would have none at all.
        if (outline == 0) return;
        if (NativeMethods.SetWindowRgn(_handle, outline, true) != 0) _cut = part;
        else NativeMethods.DeleteObject(outline);
    }

    /// <summary>The part of the window with something in it, in its own pixels: the capsule and the shadow around it.</summary>
    internal static ScreenRect SeenPart(Size window, Size capsule, Thickness shadow, bool isLow, double scale)
    {
        var (width, height) = (Math.Min(window.Width, capsule.Width + shadow.Left + shadow.Right), Math.Min(window.Height, capsule.Height + shadow.Top + shadow.Bottom));
        var (left, top) = ((window.Width - width) / 2, isLow ? window.Height - height : 0);
        var (x, y) = ((int)Math.Floor(left * scale), (int)Math.Floor(top * scale));
        return new ScreenRect(x, y, (int)Math.Ceiling((left + width) * scale) - x, (int)Math.Ceiling((top + height) * scale) - y);
    }

    /// <summary>Lets what is behind the capsule shine through it.</summary>
    /// <param name="atOnce">Before it is shown for the first time. Otherwise the picture is taken while other things go on.</param>
    private async void LookThrough(bool atOnce = false)
    {
        if (!Glass.IsOn)
        {
            (_behindIt, Behind.Background) = (null, null);
            Surface.SetResourceReference(Border.BackgroundProperty, "Surface");
            return;
        }
        if (!IsVisible || _leaving || _becomes.IsEmpty || (_isLooking && !atOnce) || !NativeMethods.GetWindowRect(new WindowInteropHelper(this).Handle, out var window)) return;

        // A little more than the capsule covers, for what lies just outside its edge colours it too.
        const double around = 24;
        var scale = VisualTreeHelper.GetDpi(this).PixelsPerDip;
        var top = Whole.VerticalAlignment == VerticalAlignment.Bottom ? (window.Bottom - window.Top) / scale - Whole.Margin.Bottom - _becomes.Height : Whole.Margin.Top;
        var place = new Int32Rect(
            (int)((window.Left + window.Right) / 2 - (_becomes.Width / 2 + around) * scale), (int)(window.Top + (top - around) * scale),
            (int)((_becomes.Width + 2 * around) * scale), (int)((_becomes.Height + 2 * around) * scale));
        var (acrossPart, downPart) = (around / (_becomes.Width + 2 * around), around / (_becomes.Height + 2 * around));

        BitmapSource? picture;
        if (atOnce) picture = Glass.Source(place);
        else
        {
            _isLooking = true;
            try { picture = await Task.Run(() => Glass.Source(place)); }
            finally { _isLooking = false; }
        }
        if (picture is null || Glass.AreAlike(_behindIt, picture)) return;
        _behindIt = picture;
        Behind.Background = new ImageBrush(picture) { Stretch = Stretch.Fill, Viewbox = new Rect(acrossPart, downPart, 1 - 2 * acrossPart, 1 - 2 * downPart) };
        Surface.SetResourceReference(Border.BackgroundProperty, "Tint");
    }

    /// <summary>The end of what is being said, for that is the part just spoken.</summary>
    public static string Tail(string text, double widest, Func<string, double> widthOf)
    {
        if (widthOf(text) <= widest) return text;
        var words = text.Split(' ');
        for (var from = 1; from < words.Length; from++)
        {
            var rest = string.Join(' ', words[from..]);
            if (widthOf(rest) <= widest) return rest;
        }
        return words[^1];
    }

    private double WidthOf(string text) => new FormattedText(text, CultureInfo.CurrentCulture, FlowDirection.LeftToRight,
        new Typeface(FontFamily, FontStyles.Normal, FontWeights.Normal, FontStretches.Normal), FontSize, Brushes.Black, VisualTreeHelper.GetDpi(this).PixelsPerDip).WidthIncludingTrailingWhitespace;

    private static bool TryGetWorkArea(nint window, out NativeMethods.RECT area)
    {
        var info = new NativeMethods.MONITORINFO { cbSize = Marshal.SizeOf<NativeMethods.MONITORINFO>() };
        var found = NativeMethods.GetMonitorInfo(NativeMethods.MonitorFromWindow(window, NativeMethods.MONITOR_DEFAULTTONEAREST), ref info);
        area = info.rcWork;
        return found;
    }

    /// <summary>On the screen the user is working on, where they last put it.</summary>
    private void PutInPlace()
    {
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd == 0 || !TryGetWorkArea(NativeMethods.GetForegroundWindow(), out var area)) return;

        var spot = _spot ?? new Point(0.5, 0);
        var low = spot.Y > 0.5;
        Whole.VerticalAlignment = low ? VerticalAlignment.Bottom : VerticalAlignment.Top;
        Whole.Margin = low ? new Thickness(38, 30, 38, 14) : new Thickness(38, 10, 38, 44);

        _placing = true;
        try
        {
            var work = new ScreenRect(area.Left, area.Top, area.Right - area.Left, area.Bottom - area.Top);
            // The second time with the size the window has on the screen it was moved to.
            for (var i = 0; i < 2; i++)
            {
                var placed = PlaceBounds(work, spot, Width, Height, VisualTreeHelper.GetDpi(this).PixelsPerDip);
                NativeMethods.SetWindowPos(hwnd, -1, placed.X, placed.Y, placed.Width, placed.Height, NativeMethods.SWP_NOACTIVATE);
            }
        }
        finally { _placing = false; }
        Cut();
    }

    internal static ScreenRect PlaceBounds(ScreenRect workArea, Point spot, double dipWidth, double dipHeight, double dpiScale)
    {
        var scale = dpiScale > 0 ? dpiScale : 1.0;
        var low = spot.Y > 0.5;
        var (w, h) = (dipWidth * scale, dipHeight * scale);
        var x = workArea.X + spot.X * workArea.Width - w / 2;
        var y = workArea.Y + spot.Y * workArea.Height - (low ? h : 0);
        return new ScreenRect((int)x, (int)y, (int)w, (int)h);
    }

    // Windows' own way of moving a window also gives it the keyboard, in the middle of what the user is writing.
    private void OnGrab(object sender, MouseButtonEventArgs e)
    {
        if (!NativeMethods.GetCursorPos(out var at) || !NativeMethods.GetWindowRect(new WindowInteropHelper(this).Handle, out var window)) return;
        if (Surface.CaptureMouse()) _grip = new Grip(at.X, at.Y, window.Left, window.Top);
    }

    private void OnPull(object sender, MouseEventArgs e)
    {
        if (_grip is not { } grip || !NativeMethods.GetCursorPos(out var at)) return;
        var (dx, dy) = (at.X - grip.X, at.Y - grip.Y);
        if (!grip.Moved && Math.Abs(dx) + Math.Abs(dy) < 4) return;
        grip.Moved = true;
        NativeMethods.SetWindowPos(new WindowInteropHelper(this).Handle, 0, grip.Left + dx, grip.Top + dy, 0, 0, NativeMethods.SWP_NOSIZE | NativeMethods.SWP_NOZORDER | NativeMethods.SWP_NOACTIVATE);
        LookThrough();
    }

    private void OnLost(object sender, MouseEventArgs e) => _grip = null;

    private void OnLetGo(object sender, MouseButtonEventArgs e)
    {
        if (_grip is not { } grip) return;
        Surface.ReleaseMouseCapture();
        if (!grip.Moved)
        {
            if (Face is Face.Rest or Face.Listening) LeafClicked?.Invoke();
            return;
        }

        if (!TryGetWorkArea(new WindowInteropHelper(this).Handle, out var area)) return;
        var top = Surface.PointToScreen(new Point(Surface.ActualWidth / 2, 0));
        var bottom = Surface.PointToScreen(new Point(0, Surface.ActualHeight));
        var scale = VisualTreeHelper.GetDpi(this).PixelsPerDip;
        double Down(double y) => Math.Clamp((y - area.Top) / (area.Bottom - area.Top), 0, 1);
        _spot = new Point(
            Math.Clamp((top.X - area.Left) / (area.Right - area.Left), 0.08, 0.92),
            Down(top.Y) > 0.5 ? Down(bottom.Y + 14 * scale) : Down(top.Y - 10 * scale));
        PutInPlace();
        Moved?.Invoke(_spot.Value);
    }

    private void OnPointerOver(object sender, MouseEventArgs e) => _pointerOver = true;

    private void OnPointerAway(object sender, MouseEventArgs e)
    {
        _pointerOver = false;
        // Somebody who has just read it needs a moment, not the whole time over again.
        if (_later.IsEnabled && Face is Face.Answer) StayFor(TimeSpan.FromSeconds(AnswerLinks.Has(BodyText) ? 30 : 3));
    }

    private void OnTrail(object sender, RoutedEventArgs e)
    {
        if (Face == Face.Working) { StopClicked?.Invoke(); return; }
        var closed = Face;
        Dismiss();
        Dismissed?.Invoke(closed);
    }

    private void OnFirst(object sender, RoutedEventArgs e)
    {
        if (Face == Face.Question) { Deny(); return; }
        try { System.Windows.Clipboard.SetText(AnswerLinks.ToCopy(BodyText)); First.Content = "Copied"; }
        catch (ExternalException) { /* Another program has the clipboard open. The button is still there. */ }
    }

    private void OnSecond(object sender, RoutedEventArgs e)
    {
        if (Face == Face.Question) Reply(true);
        else if (Face == Face.Answer && _help is { Label: InWriting } reply) { StayFor(TimeSpan.FromMinutes(5)); reply.Do(); }
        else if ((CanBeHelped(Face) || Face == Face.Answer) && _help is { } help) { Dismiss(); help.Do(); }
        else ResumeClicked?.Invoke();
    }

    private const string InWriting = "Reply";

    private void OnType(object sender, RoutedEventArgs e) => TypeClicked?.Invoke();

    private void OnForAll(object sender, RoutedEventArgs e) => ReplyForAll();
}
