using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace ClaudeStatusBar;

/// <summary>
/// The panel that lists every session above the pill when the mouse rests on the session dots.
/// One row per session (status dot, name, status with time, project), grouped by project with a
/// line between projects, the most recently active first; the row of the dot under the mouse is
/// highlighted and hovering a row highlights its dot, so it is clear which session a click opens.
///
/// Kept cheap: created on first hover and reused; rows are pooled and updated in place; content
/// is refreshed only while the panel is open.
/// </summary>
internal sealed class SessionsPanel
{
    private const double Width = 440;
    private const double RowHeight = 24;
    private const int MaxVisibleRows = 12;
    private const double GapAbovePill = 6;

    private static readonly Brush PanelBackground = Frozen(Color.FromArgb(0xF0, 0x26, 0x26, 0x26));
    private static readonly Brush PanelBorder = Frozen(Color.FromArgb(0x22, 0xFF, 0xFF, 0xFF));
    private static readonly Brush NameText = Frozen(Color.FromRgb(0xF0, 0xF0, 0xF0));
    private static readonly Brush StatusText = Frozen(Color.FromRgb(0xC0, 0xC0, 0xC0));
    private static readonly Brush DividerLine = Frozen(Color.FromArgb(0x2E, 0xFF, 0xFF, 0xFF));
    private static readonly Brush ProjectText = Frozen(Color.FromRgb(0x9A, 0x9A, 0x9A));
    private static readonly Brush RowHighlight = Frozen(Color.FromArgb(0x1A, 0xFF, 0xFF, 0xFF));

    private readonly Popup _popup;
    private readonly StackPanel _rowsHost = new();
    private readonly List<Row> _rows = new();
    private readonly Func<string, Brush> _dotBrush;
    private readonly DispatcherTimer _hoverDelay = new();
    private readonly List<string> _order = new(); // session ids, top row first
    private bool _pointerInside;
    private string? _highlightId;

    /// <summary>A row was clicked: open that session.</summary>
    public event Action<ClaudeState>? RowClicked;

    /// <summary>The highlighted session changed (from hovering a row), so the pill can ring its dot.</summary>
    public event Action<string?>? HighlightChanged;

    public event Action? Opened;
    public event Action? Closed;

    public bool IsOpen => _popup.IsOpen;

    /// <param name="target">The pill; the panel sits above it, right-aligned.</param>
    /// <param name="dotBrush">Fill for a session's dot, given its state (shared with the pill's dots).</param>
    public SessionsPanel(FrameworkElement target, Func<string, Brush> dotBrush)
    {
        _dotBrush = dotBrush;
        var scroll = new ScrollViewer
        {
            Content = _rowsHost,
            MaxHeight = RowHeight * MaxVisibleRows,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        };
        var frame = new Border
        {
            Width = Width,
            Padding = new Thickness(4),
            CornerRadius = new CornerRadius(7),
            Background = PanelBackground,
            BorderBrush = PanelBorder,
            BorderThickness = new Thickness(1),
            Child = scroll,
        };
        frame.MouseEnter += (_, _) => PointerEntered();
        frame.MouseLeave += (_, _) => PointerLeft();

        _popup = new Popup
        {
            Child = frame,
            PlacementTarget = target,
            Placement = PlacementMode.Custom,
            CustomPopupPlacementCallback = PlaceAboveRightAligned,
            AllowsTransparency = true,
            PopupAnimation = PopupAnimation.Fade,
            StaysOpen = true,
        };
        _popup.Opened += (_, _) => Opened?.Invoke();
        _popup.Closed += (_, _) => { SetHighlight(null); _order.Clear(); Closed?.Invoke(); };

        _hoverDelay.Tick += (_, _) =>
        {
            _hoverDelay.Stop();
            if (_pointerInside && !_popup.IsOpen) _popup.IsOpen = true;
            else if (!_pointerInside && _popup.IsOpen) _popup.IsOpen = false;
        };
    }

    private static CustomPopupPlacement[] PlaceAboveRightAligned(Size popup, Size target, Point offset) =>
        [new CustomPopupPlacement(new Point(target.Width - popup.Width, -popup.Height - GapAbovePill), PopupPrimaryAxis.None)];

    // ----- hover: open after a short rest, close a little after the mouse leaves both the dots and the panel -----

    public void PointerEntered()
    {
        _pointerInside = true;
        Restart(_popup.IsOpen ? TimeSpan.Zero : TimeSpan.FromMilliseconds(250));
    }

    public void PointerLeft()
    {
        _pointerInside = false;
        Restart(TimeSpan.FromMilliseconds(300));
    }

    public void Close()
    {
        _pointerInside = false;
        _hoverDelay.Stop();
        _popup.IsOpen = false;
    }

    private void Restart(TimeSpan delay)
    {
        _hoverDelay.Stop();
        if (delay == TimeSpan.Zero) return;
        _hoverDelay.Interval = delay;
        _hoverDelay.Start();
    }

    // ----- content -----

    /// <summary>Show these sessions; call each poll while open (cheap: rows are updated in place).</summary>
    public void Refresh(IReadOnlyList<ClaudeState> sessions, string? focusId)
    {
        var names = SessionNames.Build(sessions);
        // Sorted once per opening, so rows don't move under the mouse; sessions that appear meanwhile go last.
        _order.AddRange(SessionOrder.ByProject(sessions).Select(s => s.SessionId).Except(_order).ToList());
        sessions = sessions.OrderBy(s => _order.IndexOf(s.SessionId)).ToList();
        double now = StateStore.UnixNow();
        while (_rows.Count < sessions.Count)
        {
            var row = new Row(this);
            _rows.Add(row);
            _rowsHost.Children.Add(row.Divider);
            _rowsHost.Children.Add(row.Root);
        }
        for (int i = 0; i < _rows.Count; i++)
        {
            if (i < sessions.Count)
            {
                bool newProject = i > 0 && !string.Equals(sessions[i].Project, sessions[i - 1].Project, StringComparison.OrdinalIgnoreCase);
                _rows[i].Show(sessions[i], names[sessions[i].SessionId], now, focusId, newProject);
            }
            else _rows[i].Hide();
        }
        ApplyHighlight();
    }

    /// <summary>Highlight a session's row (from the pill: the dot under the mouse); null clears it.</summary>
    public void SetHighlight(string? sessionId)
    {
        if (_highlightId == sessionId) return;
        _highlightId = sessionId;
        ApplyHighlight();
    }

    private void ApplyHighlight()
    {
        foreach (var row in _rows)
            row.Root.Background = row.Session is not null && row.Session.SessionId == _highlightId ? RowHighlight : Brushes.Transparent;
    }

    private void RowHovered(Row row, bool inside)
    {
        SetHighlight(inside ? row.Session?.SessionId : null);
        HighlightChanged?.Invoke(_highlightId);
    }

    private void RowClick(Row row)
    {
        if (row.Session is { } session) RowClicked?.Invoke(session);
        Close();
    }

    private static Brush Frozen(Color color)
    {
        var brush = new SolidColorBrush(color);
        brush.Freeze();
        return brush;
    }

    /// <summary>One pooled row: dot, name, status with time, project; and the line above it when it starts another project.</summary>
    private sealed class Row
    {
        public readonly Border Root;
        public readonly Border Divider = new() { Height = 1, Margin = new Thickness(8, 4, 8, 4), Background = DividerLine };
        public ClaudeState? Session;
        private readonly SessionsPanel _panel;
        private readonly Ellipse _dot = new() { Width = 6, Height = 6, Margin = new Thickness(0, 0, 8, 0), VerticalAlignment = VerticalAlignment.Center };
        private readonly TextBlock _name = Text(NameText, 240);
        private readonly TextBlock _status = Text(StatusText, double.PositiveInfinity);
        private readonly TextBlock _project = Text(ProjectText, double.PositiveInfinity);

        public Row(SessionsPanel panel)
        {
            _panel = panel;
            _status.Margin = new Thickness(8, 0, 0, 0);
            _project.FontSize = 11;
            _project.HorizontalAlignment = HorizontalAlignment.Right;
            var projectSpace = new Border { Margin = new Thickness(12, 0, 0, 0), Child = _project };
            // No room even for "…": hide the piece of it that is left.
            projectSpace.SizeChanged += (_, e) => _project.Opacity = e.NewSize.Width < 12 ? 0 : 1;

            // Docked left to right, each taking what the ones before it left: the project, last, is cut first.
            var content = new DockPanel();
            content.Children.Add(_dot);
            content.Children.Add(_name);
            content.Children.Add(_status);
            content.Children.Add(projectSpace);

            Root = new Border
            {
                Height = RowHeight,
                Padding = new Thickness(8, 0, 8, 0),
                CornerRadius = new CornerRadius(4),
                Background = Brushes.Transparent,
                Cursor = Cursors.Hand,
                Child = content,
            };
            Root.MouseEnter += (_, _) => _panel.RowHovered(this, inside: true);
            Root.MouseLeave += (_, _) => _panel.RowHovered(this, inside: false);
            Root.MouseLeftButtonUp += (_, e) => { e.Handled = true; _panel.RowClick(this); };
        }

        public void Show(ClaudeState session, string name, double now, string? focusId, bool newProject)
        {
            Session = session;
            Root.Visibility = Visibility.Visible;
            Divider.Visibility = newProject ? Visibility.Visible : Visibility.Collapsed;
            _dot.Fill = _panel._dotBrush(session.State);
            _dot.Stroke = session.SessionId == focusId ? Brushes.White : null;
            _dot.StrokeThickness = session.SessionId == focusId ? 1 : 0;
            SetText(_name, name);
            var time = SessionText.Time(session, now);
            SetText(_status, SessionText.Status(session) + (time.Length > 0 ? $" · {time}" : ""));
            SetText(_project, SessionText.Project(session));
        }

        public void Hide()
        {
            Session = null;
            Root.Visibility = Divider.Visibility = Visibility.Collapsed;
        }

        // Assigning an equal string still invalidates layout, so skip it.
        private static void SetText(TextBlock block, string text)
        {
            if (block.Text != text) block.Text = text;
        }

        private static TextBlock Text(Brush foreground, double maxWidth) => new()
        {
            FontSize = 12,
            Foreground = foreground,
            MaxWidth = maxWidth,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
    }
}
