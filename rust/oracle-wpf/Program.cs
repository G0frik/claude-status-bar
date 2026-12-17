using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;
using ClaudeStatusBar;

internal static class Program
{
    private const BindingFlags Any = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;
    private static readonly JsonSerializerOptions Json = new() { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };
    private static readonly Type Overlay = typeof(OverlayWindow);

    [STAThread]
    private static void Main()
    {
        Console.OutputEncoding = new UTF8Encoding(false);
        using var doc = JsonDocument.Parse(new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false)).ReadToEnd());
        var input = doc.RootElement;
        CultureInfo.CurrentCulture = input.TryGetProperty("culture", out var c) ? new CultureInfo(c.GetString()!) : CultureInfo.InvariantCulture;

        foreach (var w in List(input, "describe"))
        {
            var window = Window(w[0]);
            Print(new { text = Guard(() => (string)Static("Describe", window, w[1].GetBoolean())!) });
        }
        foreach (var w in List(input, "bars"))
        {
            var fill = new Border();
            Static("SetBar", fill, Window(w));
            Print(new { height = fill.Height, color = Argb(fill.Background) });
        }
        foreach (var d in List(input, "dots")) Dots(d);
        foreach (var t in List(input, "toasts")) Toast(t);
    }

    private static IEnumerable<JsonElement> List(JsonElement e, string key) => e.TryGetProperty(key, out var v) ? v.EnumerateArray() : [];
    private static void Print(object value) => Console.WriteLine(JsonSerializer.Serialize(value, Json));
    private static object? Static(string name, params object?[] args) => Overlay.GetMethod(name, Any)!.Invoke(null, args);
    private static UsageWindow? Window(JsonElement w) => w.ValueKind == JsonValueKind.Null ? null : new UsageWindow(w[0].GetDouble(), w[1].GetDouble());
    private static string? Argb(Brush? brush) => brush is SolidColorBrush b ? b.Color.ToString(CultureInfo.InvariantCulture) : null;

    private static string Guard(Func<string> run)
    {
        try { return run(); } catch (TargetInvocationException) { return "(error)"; }
    }

    // UpdateDots on a window that was never constructed, given only the fields it uses.
    private static void Dots(JsonElement call)
    {
        var window = (OverlayWindow)RuntimeHelpers.GetUninitializedObject(Overlay);
        var panel = new StackPanel { Visibility = Visibility.Collapsed };
        Overlay.GetField("SessionDots", Any)!.SetValue(window, panel);
        Overlay.GetField("_dotWorking", Any)!.SetValue(window, new SolidColorBrush(Color.FromRgb(0xD9, 0x77, 0x57)));
        var sessions = call.GetProperty("sessions").Deserialize<List<ClaudeState>>(Json)!;
        var focusId = call.GetProperty("focus").GetString();
        Overlay.GetField("_focusId", Any)!.SetValue(window, focusId);
        Overlay.GetField("_hoveredDotId", Any)!.SetValue(window, call.TryGetProperty("hover", out var h) ? h.GetString() : null);
        Overlay.GetMethod("UpdateDots", Any)!.Invoke(window, [sessions, sessions.First(s => s.SessionId == focusId)]);
        Print(new
        {
            visible = panel.Visibility == Visibility.Visible,
            pulsing = Overlay.GetField("_pulsing", Any)!.GetValue(window),
            dots = panel.Children.OfType<Border>().Select(b => (b, dot: (Ellipse)b.Child))
                .Select(x => new { id = x.b.Tag, color = Argb(x.dot.Fill), size = x.dot.Width, ring = x.dot.StrokeThickness }),
            more = panel.Children.OfType<TextBlock>().FirstOrDefault()?.Text,
        });
    }

    // The text is built in the constructor; the window is never shown.
    private static void Toast(JsonElement call)
    {
        var app = Overlay.Assembly;
        var session = call.GetProperty("session").Deserialize<ClaudeState>(Json)!;
        var e = new SessionEvent(Enum.Parse<SessionEventKind>(call.GetProperty("kind").GetString()!), session);
        var toast = (Window)Activator.CreateInstance(app.GetType("ClaudeStatusBar.ToastWindow")!, Any, null,
            [e, call.GetProperty("name").GetString(), Colors.Red, Colors.Yellow], null)!;
        Print(new { text = AutomationProperties.GetName((DependencyObject)toast.Content) });
    }
}
