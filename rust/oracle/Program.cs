using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;

namespace ClaudeStatusBar;

/// <summary>
/// oracle &lt;command&gt;: reads a JSON fixture from standard input, runs the original code on it and
/// prints one JSON line per result. See rust/oracle/README.md for the fixtures.
/// </summary>
internal static class Program
{
    private static readonly JsonSerializerOptions Json = new() { PropertyNamingPolicy = JsonNamingPolicy.CamelCase, IncludeFields = true };

    private static int Main(string[] args)
    {
        Console.OutputEncoding = new UTF8Encoding(false);
        var text = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false)).ReadToEnd();
        var command = args.Length == 1 ? args[0] : "";
        if (command == "ui") return RunWpfOracle(text);

        Environment.Home = Path.Combine(Path.GetTempPath(), "csb-oracle", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(Data);
        try
        {
            using var doc = JsonDocument.Parse(text.Replace("{dir}", Environment.Home.Replace('\\', '/')));
            var input = doc.RootElement;
            CultureInfo.CurrentCulture = input.TryGetProperty("culture", out var c) ? new CultureInfo(c.GetString()!) : CultureInfo.InvariantCulture;
            switch (command)
            {
                case "state": State(input); break;
                case "store": Store(input); break;
                case "focus": Focus(input); break;
                case "text": Text(input); break;
                case "transitions": Transitions(input); break;
                case "policy": Policy(input); break;
                case "layout": Layout(input); break;
                case "settings": SettingsCases(input); break;
                case "usage": Usage(input); break;
                case "updater": Updater(input); break;
                case "usagefile": UsageFileCases(input); break;
                case "window": Window(input); break;
                case "chattab": ChatTabCases(input); break;
                case "editorfiles": EditorFiles(input); break;
                case "launch": Launch(input); break;
                case "verbs": Print(ThinkingVerbs.All); break;
                default: Console.Error.WriteLine($"unknown command '{command}'"); return 2;
            }
            return 0;
        }
        finally { try { Directory.Delete(Environment.Home, recursive: true); } catch { } }
    }

    private static string Data => Path.Combine(Environment.Home, ".claude", "statusbar");

    // ----- fixtures -----

    private static void Print(object? value) => Console.WriteLine(JsonSerializer.Serialize(value, Json));

    private static string? Hide(string? s) =>
        s?.Replace(Environment.Home, "{dir}").Replace(Environment.Home.Replace('\\', '/'), "{dir}");

    private static IEnumerable<JsonElement> List(JsonElement e, string key) =>
        e.TryGetProperty(key, out var v) ? v.EnumerateArray() : [];

    private static string? Str(JsonElement e, string key) =>
        e.TryGetProperty(key, out var v) && v.ValueKind != JsonValueKind.Null ? v.GetString() : null;

    private static double Num(JsonElement e, string key, double or = 0) => e.TryGetProperty(key, out var v) ? v.GetDouble() : or;

    private static bool Flag(JsonElement e, string key) => e.TryGetProperty(key, out var v) && v.GetBoolean();

    private static List<ClaudeState> Sessions(JsonElement list) =>
        list.EnumerateArray().Select(s => s.Deserialize<ClaudeState>(Json)!).ToList();

    /// <summary>Apply a step's file changes; a file written in step n gets its own write time unless one is given.</summary>
    private static void Apply(JsonElement step, int index)
    {
        string Full(string relative) => Path.Combine(Environment.Home, relative.Replace('/', '\\'));
        foreach (var path in List(step, "delete")) File.Delete(Full(path.GetString()!));
        foreach (var path in List(step, "rmdir")) Directory.Delete(Full(path.GetString()!), recursive: true);
        foreach (var path in List(step, "mkdir")) Directory.CreateDirectory(Full(path.GetString()!));
        if (step.TryGetProperty("write", out var write))
            foreach (var file in write.EnumerateObject())
            {
                var full = Full(file.Name);
                Directory.CreateDirectory(Path.GetDirectoryName(full)!);
                if (file.Value.ValueKind == JsonValueKind.String) File.WriteAllText(full, file.Value.GetString());
                else File.WriteAllBytes(full, Convert.FromBase64String(file.Value.GetProperty("b64").GetString()!));
                File.SetLastWriteTimeUtc(full, DateTime.UnixEpoch.AddSeconds(1_700_000_000 + index));
            }
        if (step.TryGetProperty("mtime", out var times))
            foreach (var file in times.EnumerateObject())
                File.SetLastWriteTimeUtc(Full(file.Name), DateTime.UnixEpoch.AddSeconds(file.Value.GetDouble()));
    }

    private static void Steps(JsonElement input, Action<JsonElement> afterEach)
    {
        int index = 0;
        foreach (var step in List(input, "steps")) { Apply(step, index++); afterEach(step); }
    }

    private static object Shown(ClaudeState s) => new
    {
        s.State, s.Label, s.Tool, s.Project, s.SessionId, s.Title, Transcript = Hide(s.Transcript),
        s.StartedAt, s.Ts, s.Pid, s.Detail, s.LastTurnSeconds,
    };

    // ----- sessions -----

    private static void State(JsonElement input)
    {
        double now = 0;
        var store = new StateStore(Data, () => now);
        Steps(input, step =>
        {
            now = Num(step, "now", now);
            Print(new { state = Shown(store.Poll()), sessionCount = store.SessionCount() });
        });
    }

    private static void Store(JsonElement input)
    {
        double now = 0;
        HashSet<int> gone = [];
        var store = new SessionStore(Data, () => now, pid => gone.Contains(pid));
        Steps(input, step =>
        {
            now = Num(step, "now", now);
            foreach (var pid in List(step, "gone")) gone.Add(pid.GetInt32());
            var sessions = store.Poll();
            var dir = Path.Combine(Data, "sessions.d");
            Print(new
            {
                store.AnyTracked,
                sessions = sessions.Select(s => new { session = Shown(s), conversation = SessionStore.HasConversation(s) }),
                files = Directory.Exists(dir) ? Directory.GetFiles(dir).Select(Path.GetFileName) : [],
            });
        });
    }

    private static void Focus(JsonElement input)
    {
        foreach (var call in List(input, "calls"))
            Print(new { focus = SessionFocus.Pick(Sessions(call.GetProperty("sessions")), Str(call, "current"))?.SessionId });
        foreach (var state in List(input, "ranks")) Print(new { rank = SessionFocus.Rank(state.GetString()!) });
    }

    private static void Text(JsonElement input)
    {
        foreach (var group in List(input, "groups"))
        {
            var sessions = Sessions(group);
            var names = SessionNames.Build(sessions);
            Print(new { names = sessions.Select(s => names[s.SessionId]), order = SessionOrder.ByProject(sessions).Select(s => s.SessionId) });
        }
        double now = Num(input, "now");
        foreach (var s in input.TryGetProperty("sessions", out var list) ? Sessions(list) : [])
            Print(new { status = SessionText.Status(s), project = SessionText.Project(s), time = SessionText.Time(s, now) });
        foreach (var d in List(input, "durations")) Print(new { duration = SessionText.Duration(d.GetDouble()) });
        foreach (var d in List(input, "subjects")) Print(new { subject = SessionText.PermissionSubject(d.GetString()!) });
    }

    private static void Transitions(JsonElement input)
    {
        var transitions = new SessionTransitions();
        foreach (var update in List(input, "updates"))
            Print(transitions.Update(Sessions(update)).Select(e => new { kind = e.Kind.ToString(), session = Shown(e.Session) }));
    }

    private static void Policy(JsonElement input)
    {
        foreach (var call in List(input, "calls"))
        {
            var kind = Enum.Parse<SessionEventKind>(Str(call, "kind")!);
            var settings = Settings.Parse(call.GetProperty("settings").GetRawText());
            var e = new SessionEvent(kind, new ClaudeState { LastTurnSeconds = Num(call, "lastTurnSeconds") });
            Print(new { show = NotificationPolicy.ShouldShow(e, settings, Flag(call, "busy"), Flag(call, "looking")), dismisses = NotificationPolicy.Dismisses(kind) });
        }
    }

    private static void Layout(JsonElement input)
    {
        foreach (var p in List(input, "place"))
            Print(ToastLayout.Place(Num(p, "left"), Num(p, "width"), Num(p, "top"), (int)Num(p, "count"), Num(p, "height"))
                .Select(b => new { b.Left, b.Top, b.Width }));
        foreach (var t in List(input, "tops"))
            Print(ToastLayout.Tops(Num(t, "anchor"), List(t, "heights").Select(h => h.GetDouble()).ToList()));
    }

    // ----- settings and usage -----

    private static void SettingsCases(JsonElement input)
    {
        // The file has to be there before anything touches Settings: Shared loads it once.
        var path = Path.Combine(Data, "win-settings.json");
        if (input.TryGetProperty("file", out var file)) File.WriteAllText(path, file.GetString());
        if (Flag(input, "save"))
        {
            Settings.Shared.Save();
            Print(new { saved = File.ReadAllText(path) });
        }
        var options = (JsonSerializerOptions)typeof(Settings).GetField("Options", BindingFlags.NonPublic | BindingFlags.Static)!.GetValue(null)!;
        foreach (var text in List(input, "parse"))
        {
            try { Print(new { json = JsonSerializer.Serialize(Settings.Parse(text.GetString()!), options) }); }
            catch (Exception) { Print(new { error = true }); }
        }
    }

    private static void Usage(JsonElement input)
    {
        double now = 0;
        var store = new UsageStore(Data, () => now);
        Steps(input, step =>
        {
            now = Num(step, "now", now);
            Print(store.Poll());
        });
    }

    private static string? ReadUsage()
    {
        var path = Path.Combine(Data, "usage.json");
        return File.Exists(path) ? File.ReadAllText(path) : null;
    }

    private static void Updater(JsonElement input)
    {
        var log = new List<string>();
        var updater = new UsageUpdater(null, Environment.Home, new UsageFile(Path.Combine(Data, "usage.json"), log.Add));
        Steps(input, _ =>
        {
            updater.TickAsync(CancellationToken.None).GetAwaiter().GetResult();
            Print(new { usage = ReadUsage(), log = log.ToArray(), files = Directory.GetFiles(Data).Select(Path.GetFileName) });
            log.Clear();
        });
    }

    private static void UsageFileCases(JsonElement input)
    {
        var log = new List<string>();
        var file = new UsageFile(Path.Combine(Data, "usage.json"), log.Add);
        foreach (var call in List(input, "calls"))
        {
            if (Str(call, "existing") is { } existing) File.WriteAllText(Path.Combine(Data, "usage.json"), existing);
            if (Str(call, "status") is { } status) file.Status(Str(call, "source")!, status);
            if (Str(call, "response") is { } response)
            {
                try
                {
                    using var doc = JsonDocument.Parse(response);
                    if (UsageFile.Parse(doc.RootElement) is { } usage) file.Write(usage, Str(call, "source")!, (long)Num(call, "ts"));
                    else log.Add("(nothing parsed)");
                }
                catch (Exception) { log.Add("(error)"); }
            }
            Print(new { usage = ReadUsage(), ts = file.ReadTimestamp(), log = log.ToArray() });
            log.Clear();
        }
    }

    // ----- windows and chat tabs -----

    private sealed class FakeProcesses(JsonElement call) : IProcessTable
    {
        private readonly List<ProcessInfo> _all = List(call, "processes").Select(p => new ProcessInfo(p[0].GetInt32(), p[1].GetInt32(), p[2].GetString()!)).ToList();
        public ProcessInfo? Get(int pid) => _all.FirstOrDefault(p => p.Pid == pid);
    }

    private sealed class FakeWindows(JsonElement call) : IWindowTable
    {
        private readonly List<WindowInfo> _all = List(call, "windows").Select(w => new WindowInfo(w[0].GetInt32(), w[1].GetInt32(), w[2].GetString()!, w[3].GetInt32())).ToList();
        public IReadOnlyList<WindowInfo> ForProcess(int pid) => _all.Where(w => w.Pid == pid).OrderBy(w => w.ZOrder).ToList();
    }

    private static void Window(JsonElement input)
    {
        foreach (var call in List(input, "calls"))
        {
            var chain = SessionWindows.ResolveChain((int)Num(call, "pid"), Str(call, "project") ?? "", new FakeProcesses(call), new FakeWindows(call));
            Print(chain is null ? null : new { chain.SessionPid, chain.ParentPid, window = (long)chain.Window.Handle, owner = chain.Window.Pid });
        }
        foreach (var exe in List(input, "exes")) Print(new { isSession = SessionWindows.IsSessionProcess(exe.GetString()!) });
    }

    private sealed class FakeEditor(JsonElement call) : IEditorFiles
    {
        public readonly List<string> RouteChecks = [];
        public string? ProductJson(string editorExe) => Str(call, "product");
        public bool HasOpenRoute(string extensionDir) { RouteChecks.Add(extensionDir); return !Flag(call, "noRoute"); }
    }

    private static void ChatTabCases(JsonElement input)
    {
        foreach (var call in List(input, "plans"))
        {
            var files = new FakeEditor(call);
            var (tab, reason) = ChatTabLink.Plan(Str(call, "id")!, Str(call, "session"), Str(call, "parent"), Str(call, "owner"), files);
            Print(new { reason, tab, files.RouteChecks });
        }
        foreach (var json in List(input, "products")) Print(new { protocol = ChatTabLink.UrlProtocol(json.GetString()) });
        foreach (var js in List(input, "extensions")) Print(new { route = ChatTabLink.HasOpenRoute(js.GetString()!) });
    }

    private static void EditorFiles(JsonElement input)
    {
        var files = new InstalledEditorFiles();
        Steps(input, step => Print(new
        {
            product = List(step, "product").Select(e => files.ProductJson(e.GetString()!)),
            route = List(step, "route").Select(e => files.HasOpenRoute(e.GetString()!)),
        }));
    }

    private static void Launch(JsonElement input)
    {
        foreach (var tab in List(input, "tabs"))
        {
            var info = EditorLauncher.StartInfo(new ChatTab(Str(tab, "exe")!, Str(tab, "uri")!, ""));
            Print(new { info.FileName, arguments = info.ArgumentList, info.WorkingDirectory, info.UseShellExecute, info.CreateNoWindow });
        }
        foreach (var name in List(input, "variables")) Print(new { removed = EditorLauncher.IsSessionVariable(name.GetString()!) });
        if (input.TryGetProperty("debounce", out var debounce))
        {
            var now = DateTime.UnixEpoch;
            var gate = new Debounce(TimeSpan.FromSeconds(2), () => now);
            foreach (var entry in debounce.EnumerateArray())
            {
                now = DateTime.UnixEpoch.AddMilliseconds(entry[0].GetInt64());
                Print(new { enter = gate.TryEnter(entry[1].GetString()!) });
            }
        }
    }

    // ----- helpers inside the WPF classes: a second program, since they can't be linked here -----

    private static int RunWpfOracle(string input)
    {
        var exe = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "oracle-wpf", "bin", "out", "oracle-wpf.exe"));
        using var p = Process.Start(new ProcessStartInfo(exe)
        {
            UseShellExecute = false, RedirectStandardInput = true, RedirectStandardOutput = true,
            StandardInputEncoding = new UTF8Encoding(false), StandardOutputEncoding = new UTF8Encoding(false),
        })!;
        p.StandardInput.Write(input);
        p.StandardInput.Close();
        Console.Write(p.StandardOutput.ReadToEnd());
        p.WaitForExit();
        return p.ExitCode;
    }
}
