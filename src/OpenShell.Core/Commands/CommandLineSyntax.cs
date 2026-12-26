using System.Text;
using OpenShell.Errors;
using OpenShell.Variables;

namespace OpenShell.Commands;

/// <summary>保留词首是否为字面量及未被引号保护的数组分界。带引号的 -x 不能变成开关。</summary>
public readonly record struct CommandWord(string Value, bool Literal = false, string[]? Elements = null)
{
    internal CommandWord AfterPrefix(int length)
    {
        if (Elements is null) return new(Value[length..], true);
        var values = (string[])Elements.Clone();
        values[0] = values[0][length..];
        return new(Value[length..], true, values);
    }
}

/// <summary>单命令和管道的共用词法。只在语法边界确定后才替换变量。</summary>
public static class CommandLineSyntax
{
    private readonly record struct Character(int At, char Value, char Quote, bool Boundary, bool Escaped)
    {
        public bool Bare => Quote == '\0' && !Boundary && !Escaped;
    }

    private static IEnumerable<Character> Scan(string line)
    {
        char quote = '\0';
        for (var i = 0; i < line.Length; i++)
        {
            var c = line[i];
            if (quote != '\'' && c == '`' && i + 1 < line.Length)
            {
                i++;
                yield return new(i, line[i], quote, false, true);
            }
            else if (quote != '\0' && c == quote && i + 1 < line.Length && line[i + 1] == quote)
            {
                // 两个相同的定界符代表字面量，如 'O''Brien'。
                i++;
                yield return new(i, c, quote, false, true);
            }
            else if (c is '\'' or '"' && (quote == '\0' || quote == c))
            {
                yield return new(i, c, quote, true, false);
                quote = quote == '\0' ? c : '\0';
            }
            else yield return new(i, c, quote, false, false);
        }
        if (quote != '\0') throw new CommandArgumentException("Unterminated quoted argument.");
    }

    public static int FindOperator(string line, char op)
    {
        if (!line.Contains(op)) return -1;
        foreach (var ch in Scan(line))
        {
            if (!ch.Bare || ch.Value != op) continue;
            var i = ch.At;
            if (op == '>' && ((i > 0 && line[i - 1] == '-') || (i + 1 < line.Length && line[i + 1] == '='))) continue;
            return i;
        }
        return -1;
    }

    public static List<string> Pipeline(string line)
    {
        var result = new List<string>();
        var start = 0;
        foreach (var ch in Scan(line))
        {
            if (!ch.Bare || ch.Value != '|') continue;
            result.Add(line[start..ch.At]);
            start = ch.At + 1;
        }
        result.Add(line[start..]);
        return result;
    }

    public static List<CommandWord> Words(string line, IVariableRegistry? variables = null)
    {
        var words = new List<CommandWord>();
        var value = new StringBuilder();
        var expand = new StringBuilder();
        List<string>? elements = null;
        var literal = false;
        var started = false;
        void FlushText()
        {
            if (expand.Length == 0) return;
            var part = expand.ToString();
            value.Append(variables is not null && part.Contains('$')
                ? VariableExpander.ExpandInterpolation(part, variables) : part);
            expand.Clear();
        }
        void FinishWord()
        {
            if (!started) return;
            FlushText();
            var last = value.ToString();
            if (elements is not null)
            {
                elements.Add(last);
                words.Add(new(string.Join(',', elements), literal, elements.ToArray()));
            }
            else words.Add(new(last, literal, last.Contains(',') ? [last] : null));
            value.Clear();
            started = false;
            elements = null;
        }
        foreach (var ch in Scan(line))
        {
            if (ch.Bare && char.IsWhiteSpace(ch.Value))
            {
                FinishWord();
                continue;
            }
            if (!started)
            {
                started = true;
                literal = ch.Boundary || ch.Escaped || ch.Value == '$';
            }
            if (ch.Boundary) FlushText();
            else if (ch.Bare && ch.Value == ',')
            {
                FlushText();
                (elements ??= []).Add(value.ToString());
                value.Clear();
            }
            else if (ch.Quote == '\'' || ch.Escaped)
            {
                FlushText();
                value.Append(ch.Value);
            }
            else expand.Append(ch.Value);
        }
        FinishWord();
        return words;
    }

    /// <summary>仅从未加引号的独立开关读取 ADR-0049 的通用参数。</summary>
    public static (CommandWord[] Remaining, bool WhatIf, bool Confirm) StripCommonParams(CommandWord[] words)
    {
        var remaining = new List<CommandWord>(words.Length);
        bool whatIf = false, confirm = false;
        foreach (var word in words)
        {
            var name = word.Value;
            var flag = true;
            var colon = name.IndexOf(':');
            if (colon >= 0)
            {
                var arg = name[(colon + 1)..];
                flag = !arg.Equals("$false", StringComparison.OrdinalIgnoreCase) && !arg.Equals("false", StringComparison.OrdinalIgnoreCase);
                name = name[..colon];
            }
            if (!word.Literal && (name.Equals("-WhatIf", StringComparison.OrdinalIgnoreCase)
                                  || (colon < 0 && name.Equals("-wi", StringComparison.OrdinalIgnoreCase))))
                whatIf = flag;
            else if (!word.Literal && (name.Equals("-Confirm", StringComparison.OrdinalIgnoreCase)
                                       || (colon < 0 && name.Equals("-cf", StringComparison.OrdinalIgnoreCase))))
                confirm = flag;
            else remaining.Add(word);
        }
        return (remaining.ToArray(), whatIf, confirm);
    }
}
