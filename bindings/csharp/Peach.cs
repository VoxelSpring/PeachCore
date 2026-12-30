using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace Peach;

public sealed record Block(int[] Cell, int BlockId);
public sealed record Scene(int[] Size, int[] Spawn, Block[] Blocks);
public sealed record Voxel(ulong Version, ushort Block);
public sealed record Hit(int[] Cell, ushort Block, double Distance);

/// A typed reference into a single batch. Failed commands do not hide later replies.
public sealed class Reply<T>
{
    private readonly Func<JsonElement> read;
    private readonly Func<JsonElement, T> parse;
    internal Reply(Func<JsonElement> read, Func<JsonElement, T> parse) =>
        (this.read, this.parse) = (read, parse);

    public bool Ok => read().GetProperty("ok").GetBoolean();
    public string? Error => Ok ? null : read().GetProperty("error").GetString();
    public T Result => Ok ? parse(read().GetProperty("result")) : throw new InvalidOperationException(Error);
}

/// Build one batch, run it once, then inspect the typed replies.
public sealed class Batch
{
    private readonly List<string> requests = [];
    private JsonElement[]? replies;
    private bool started;

    private Reply<T> Add<T>(object command, Func<JsonElement, T> parse)
    {
        if (started) throw new InvalidOperationException("Batch already started");
        int index = requests.Count;
        requests.Add(JsonSerializer.Serialize(command));
        return new Reply<T>(() => replies?[index] ?? throw new InvalidOperationException("Batch has no replies"), parse);
    }

    private static ulong Version(JsonElement r) => r.GetProperty("version").GetUInt64();
    public Reply<ulong> Load(Scene scene) => Add(new
    {
        op = "load",
        scene = new
        {
            schema = "peach.scene/1", size = scene.Size, spawn = scene.Spawn,
            blocks = scene.Blocks.Select(b => new { cell = b.Cell, block = b.BlockId })
        }
    }, Version);
    public Reply<ulong> Set(int[] cell, int block) => Add(new { op = "set", cell, block }, Version);
    public Reply<Voxel> Get(int[] cell) => Add(new { op = "get", cell },
        r => new Voxel(Version(r), r.GetProperty("block").GetUInt16()));
    public Reply<int[][]?> Path(int[] size, int[] start, int[] goal) =>
        Add(new { op = "path", size, start, goal }, r => r.GetProperty("path").Deserialize<int[][]>());
    public Reply<Hit?> Raycast(double[] origin, double[] direction, double limit) =>
        Add<Hit?>(new { op = "raycast", origin, direction, limit }, r =>
            r.ValueKind == JsonValueKind.Null ? null : new Hit(
                r.GetProperty("cell").Deserialize<int[]>() ?? throw new InvalidDataException("Missing cell"),
                r.GetProperty("block").GetUInt16(), r.GetProperty("distance").GetDouble()));

    public async Task RunAsync(string engine, CancellationToken cancellation = default)
    {
        if (started) throw new InvalidOperationException("Batch already started");
        started = true;
        if (requests.Count == 0) return;
        var file = System.IO.Path.GetTempFileName();
        try
        {
            await File.WriteAllLinesAsync(file, requests, new UTF8Encoding(false), cancellation);
            var options = new ProcessStartInfo(engine)
            {
                UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
                ArgumentList = { "bridge", file }
            };
            using var process = Process.Start(options) ?? throw new IOException("Unable to launch peach");
            var output = process.StandardOutput.ReadToEndAsync();
            var errors = process.StandardError.ReadToEndAsync();
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(cancellation);
            deadline.CancelAfter(TimeSpan.FromSeconds(30));
            try
            {
                await process.WaitForExitAsync(deadline.Token);
            }
            catch (OperationCanceledException)
            {
                if (!process.HasExited) process.Kill(entireProcessTree: true);
                await process.WaitForExitAsync();
                throw;
            }
            string stderr = await errors;
            if (process.ExitCode != 0) throw new IOException($"peach exited {process.ExitCode}: {stderr}");
            using var reader = new StringReader(await output);
            var parsed = new JsonElement[requests.Count];
            for (int i = 0; i < parsed.Length; i++)
            {
                string line = reader.ReadLine() ?? throw new InvalidDataException($"Missing peach reply {i + 1}");
                var row = JsonSerializer.Deserialize<JsonElement>(line);
                if (row.GetProperty("ok").GetBoolean()) _ = row.GetProperty("result");
                else if (row.GetProperty("error").GetString() is null)
                    throw new InvalidDataException($"Missing peach error {i + 1}");
                parsed[i] = row;
            }
            if (reader.ReadLine() != null) throw new InvalidDataException("Extra peach reply");
            replies = parsed;
        }
        finally { File.Delete(file); }
    }
}
