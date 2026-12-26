namespace OpenShell.Commands;

/// <summary>
/// Static alias expander. Per ADR-0024 §2, alias expansion is a text replacement that
/// re-parses the result. Expansion is token-based: a complete token (between whitespace
/// or at the start of the input) is replaced only if it matches an alias name exactly.
/// Tokens inside quotes and option tokens (starting with <c>-</c>) are never expanded.
/// Functions take precedence over aliases: if a token names a function, it is left
/// untouched (the dispatcher resolves it later).
/// Multi-level expansion is bounded by <see cref="MaxDepth"/> to guarantee termination
/// even if the registry somehow contains a cycle (the registry also self-checks on
/// mutation, but the bound is defence-in-depth).
/// </summary>
public static class AliasExpander
{
    /// <summary>Maximum expansion depth. Per ADR-0024: at most 10 levels of aliasing.</summary>
    public const int MaxDepth = 10;

    /// <summary>
    /// Expand all alias tokens in <paramref name="input"/> using <paramref name="aliases"/>.
    /// Returns the expanded command string (possibly equal to <paramref name="input"/>
    /// when no aliases match). Quoted tokens are preserved verbatim; option tokens
    /// (starting with <c>-</c>) are skipped; function names are skipped (function
    /// resolution is the dispatcher's responsibility).
    /// </summary>
    /// <param name="input">Raw command line typed by the user.</param>
    /// <param name="aliases">Alias registry for resolution.</param>
    /// <returns>Expanded command string, or <paramref name="input"/> unchanged if no expansion occurred.</returns>
    public static string Expand(string input, IAliasRegistry aliases)
    {
        if (string.IsNullOrWhiteSpace(input)) return input;
        ArgumentNullException.ThrowIfNull(aliases);

        var current = input;
        for (int depth = 0; depth < MaxDepth; depth++)
        {
            // 仅替换命令位置的第一个词。其余文本保持原样，参数中的空格和引号不经重组。
            var command = current.AsSpan().TrimStart();
            if (command.IsEmpty || command[0] is '-' or '\'' or '"') break;
            int length = 0;
            while (length < command.Length && !char.IsWhiteSpace(command[length])) length++;
            var name = command[..length].ToString();
            if (aliases.ResolveFunction(name) is not null || aliases.Resolve(name) is not { } alias) break;
            current = string.Concat(alias.Command, command[length..]);
        }
        return current;
    }
}
