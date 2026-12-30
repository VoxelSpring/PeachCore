# 从 TypeScript、Lua 和 C# 操作桃核世界

三套 SDK 都调用 [peach bridge](../tools/peach/src/bridge.rs)。适合用脚本检查编辑器场景、批量修改方块、验证通行路线和射线命中。每次启动一个独立的开发进程，按顺序处理一批命令，退出后释放世界。游戏窗口、在线服务器和存档都不会被修改。脚本运行在调用方进程中，无法通过这些接口接管游戏的逐帧回调。

## TypeScript

在项目里引用 [peach.ts](typescript/peach.ts)，使用能直接执行 TypeScript 的 Node.js 22.18+。运行期只用 Node 内置模块。下例从仓库根目录读取[编辑器样例](../tools/editor/demo.json)，将脚本放在仓库根目录后，传入 peach 可执行文件路径。

```ts
import { readFileSync } from 'node:fs';
import { load, get, path, run } from './bindings/typescript/peach.ts';

const scene = JSON.parse(readFileSync('tools/editor/demo.json', 'utf8'));
const [loaded, cell, route] = run(process.argv[2], [
  load(scene), get([2, 0, 1]), path(scene.size, scene.spawn, [0, 0]),
]);
if (!loaded.ok) throw new Error(loaded.error);
if (cell.ok) console.log(cell.result.block);
if (route.ok) console.log(route.result.path);
```

`run` 使用标准输入，同步执行，超时 30 秒，输出缓冲上限 32 MiB。返回元组按输入顺序推断每一项的结果类型。启动失败、超时和响应格式错误会抛出异常。

## Lua

使用 Lua 5.4 和 dkjson 2.8。将 [peach.lua](lua/peach.lua) 加入模块路径。需要允许读写临时文件和使用 `io.popen` 的 Lua 宿主。引擎路径应指向受信任的程序，Windows 路径中不支持双引号、百分号和感叹号。

```lua
local peach = require('peach')
local replies = peach.run(arg[1], {
    peach.set({1, 0, 0}, 4),
    peach.raycast({0.5, 0.5, 0.5}, {1, 0, 0}, 5),
})
for _, reply in ipairs(replies) do assert(reply.ok, reply.error) end
local hit = replies[2].result
if hit ~= peach.null then print(hit.block, hit.distance) end
```

无命中与无可达路线使用 `peach.null`。调用阻塞至子进程退出，进程和协议错误可以用 `pcall` 捕获。

## C#

在 .NET 8 或更高版本的项目中引用 [Peach.csproj](csharp/Peach.csproj)。每个 `Batch` 只运行一次，读取结果前先等待 `RunAsync` 完成。可传入取消令牌，默认超时 30 秒。

```csharp
using Peach;

var batch = new Batch();
var write = batch.Set([1, 0, 0], 4);
var route = batch.Path([3, 2], [0, 0], [2, 0]);
await batch.RunAsync(args[0]);
if (!write.Ok) throw new InvalidOperationException(write.Error);
if (route.Ok) Console.WriteLine(route.Result?.Length ?? 0);
```

## 命令与错误处理

| 操作 | 参数 | 成功时的结果 |
| --- | --- | --- |
| `load` | 编辑器导出的 `peach.scene/1` 对象 | 整体替换世界，返回版本号。无效场景保留旧世界 |
| `set` | 整数 XYZ 格坐标和 0–65535 的方块值，0 清空 | 返回版本号，只有实际变化才递增 |
| `get` | 整数 XYZ 格坐标 | 返回版本号和方块值 |
| `path` | XZ 尺寸、起点和终点，每轴 1–512 格 | 返回含两端的路径，无法到达时为 null。Y=0 的非空格会阻挡通行 |
| `raycast` | XYZ 起点、非零方向、最大距离（米） | 返回命中格、方块值和距离，无命中为 null |

`peach bridge <文件>` 读取 UTF-8 JSONL，`peach bridge -` 从标准输入读取。每条请求一行，最大 4 MiB，每批最多同时保留 4096 个非空区块。每条回复为 `{"ok":true,"result":...}` 或 `{"ok":false,"error":"..."}`。单条命令被拒绝后仍会处理后续命令，批次不会整体回滚。C# 将版本号、路径从结果对象中取出直接返回，访问失败项的 `Result` 会抛出异常。

## 云端回归

Windows 工作流在构建出引擎后执行 `./bindings/test.ps1 -Engine ./target/debug/peach.exe`。脚本严格检查 TypeScript 类型，通过 .NET 运行 C# 用例，使用锁定摘要的 Lupa 和 dkjson 在 Lua 5.4 执行 Lua 脚本。三套用例都从同一张 3×2 地图开始，验证绕障、射线距离、拒绝非法方块、清除方块和重新查询。
