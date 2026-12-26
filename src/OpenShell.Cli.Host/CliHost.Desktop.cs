using System.Text;
using OpenShell.Commands;
using OpenShell.Errors;
using OpenShell.Paths;

namespace OpenShell.Cli.Host;

internal sealed partial class CliHost
{
    // 只在串行的桌面子进程中调用。会话共用别名、变量、语言模式与操作日志。
    internal async Task<object> ExecuteDesktopAsync(string line, ItemPath location, CancellationToken ct)
    {
        var stdout = Console.Out;
        var stderr = Console.Error;
        using var output = new BoundedWriter();
        using var diagnostic = new BoundedWriter();
        var errors = new List<ErrorRecord>();
        void OnError(object? _, ErrorRecord error)
        {
            if (errors.Count < 100) errors.Add(error);
        }

        CurrentLocation = location;
        _vars.SetAutomatic("PWD", location);
        _errors.ErrorWritten += OnError;
        Console.SetOut(output);
        Console.SetError(diagnostic);
        try
        {
            if (!TryHandleLangDirective(line))
            {
                if (TryReadVariable(line, out var value))
                    Console.WriteLine(value?.ToString() ?? "");
                else
                {
                    (line, _verbose, _jsonMode) = StripGlobalSwitches(line);
                    await DispatchAsync(AliasExpander.Expand(line, _aliases), ct);
                }
            }
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            _errors.Write(ErrorRecord.FromException(ex, phase: ErrorPhase.Operation));
        }
        finally
        {
            Console.SetOut(stdout);
            Console.SetError(stderr);
            _errors.ErrorWritten -= OnError;
        }
        foreach (var error in errors) diagnostic.WriteLine($"{error.Category}: {error.Message}");
        _lastSuccess = errors.Count == 0;
        _lastExitCode = _lastSuccess ? ExitCodes.Success : ExitCodes.For(errors[^1].Category);
        _vars.SetAutomatic("?", _lastSuccess);
        _vars.SetAutomatic("LASTEXITCODE", _lastExitCode);
        _vars.SetAutomatic("PWD", CurrentLocation);
        _vars.SetAutomatic("ERROR", errors.LastOrDefault()!);
        _vars.SetAutomatic("ERRORS", errors.ToArray());
        return new
        {
            output = output.ToString(), error = diagnostic.ToString(), exitCode = _lastExitCode,
            location = CurrentLocation.Display, language = _langMode.ToString().ToLowerInvariant()
        };
    }

    private sealed class BoundedWriter : TextWriter
    {
        private readonly StringBuilder _text = new();
        public override Encoding Encoding => Encoding.UTF8;
        public override void Write(char value)
        {
            if (_text.Length < 262144) _text.Append(value);
            else if (_text.Length == 262144) _text.Append('…');
        }
        public override string ToString() => _text.ToString();
    }
}
