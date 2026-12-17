namespace ClaudeStatusBar;

/// <summary>
/// Stands in for System.Environment in the linked files: a type in their own namespace wins over
/// one from a using directive. The user profile is always the case's own throwaway folder, so
/// nothing here can reach the real ~/.claude.
/// </summary>
internal static class Environment
{
    public enum SpecialFolder { UserProfile }

    public static string Home { get; set; } = "";
    public static string NewLine => System.Environment.NewLine;
    public static int ProcessId => System.Environment.ProcessId;

    public static string GetFolderPath(SpecialFolder folder)
    {
        var real = System.Environment.GetFolderPath(System.Environment.SpecialFolder.UserProfile);
        var claude = System.IO.Path.GetFullPath(System.IO.Path.Combine(real, ".claude"));
        if (Home.Length == 0 || System.IO.Path.GetFullPath(System.IO.Path.Combine(Home, ".claude")).Equals(claude, StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException("refusing to use the real user profile");
        return Home;
    }
}
