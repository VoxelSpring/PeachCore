using Peach;

var batch = new Batch();
var loaded = batch.Load(new Scene([3, 2], [0, 0], [new Block([1, 0, 0], 4)]));
var read = batch.Get([1, 0, 0]);
var route = batch.Path([3, 2], [0, 0], [2, 0]);
var hit = batch.Raycast([0.5, 0.5, 0.5], [1, 0, 0], 5);
var bad = batch.Set([1, 0, 0], 65536);
var changed = batch.Set([1, 0, 0], 0);
var miss = batch.Raycast([0.5, 0.5, 0.5], [1, 0, 0], 5);
var closed = batch.Get([1, 0, 0]);
await batch.RunAsync(args[0]);
if (loaded.Result != 1 || read.Result != new Voxel(1, 4)
    || route.Result is not [[0, 0], [0, 1], [1, 1], [2, 1], [2, 0]]
    || hit.Result is not { Block: 4, Distance: 0.5, Cell: [1, 0, 0] }
    || bad.Ok || string.IsNullOrEmpty(bad.Error) || changed.Result != 2
    || miss.Result != null || closed.Result != new Voxel(2, 0))
    throw new InvalidDataException("Unexpected peach result");
Console.WriteLine("C# bridge passed");
