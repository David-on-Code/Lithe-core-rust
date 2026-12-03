# 最近项目导入 / Recent projects import

[中文](#中文) · [English](#english)

## 中文

插件可以把其他工具最近打开的项目并入 Lithe 的最近项目列表。插件自己读取并理解来源工具的记录格式，把规范化的条目交给宿主；宿主负责合并、去重、排序、容量和持久化，插件不读写宿主的历史存储。来源格式、目录发现和路径宏展开都是插件的工具知识，Core 与宿主不按工具名加分支。

| 项目 | 内容 |
| --- | --- |
| 宿主方法 | `lithe/host/workspace/recentProjects.importEntries`：`{entries: [{path, lastOpenedAt}]}` → `{added, removed}` |
| 能力版本 | 无新版本；方法在现有协议内增加，经 `getCapabilities` 发现 |
| API 编号 | API-05（工作区上下文） |
| 权限 | `workspace.recentProjects.import`（单独的方法授权，不随 `workspace` 服务授予），需要 `backend` 声明 |
| 激活事件 | 没有专用激活；后端按插件自己的声明启动（如 `onWorkspaceOpen`），导入由用户运行插件命令发起 |
| Lithe 桌面端 | 接线中；未注册处理器的宿主在 `getCapabilities` 中不列出该方法 |
| 官方 SDK | Rust、Go、Node、Java 随本扩展的下一次发布提供调用封装 |

### 请求与合并规则

| 部分 | 规则 |
| --- | --- |
| `entries` | 1–1024 个对象，每个恰好两个字段：`path` 与 `lastOpenedAt` |
| `path` | 非空绝对本地路径，最多 4096 UTF-8 字节，不含 NUL；是运行 Lithe 的机器上的路径 |
| `lastOpenedAt` | 非负整数，Unix 毫秒 |
| 合并 | 已列出的路径保留两者中较新的时间；新路径加入；保留列表按宿主容量排序裁剪 |
| 回答 | `added` 为新增保留的路径，`removed` 为合并与裁剪后不再保留的路径；不返回其余历史 |
| 限额 | 整个请求另受 `hostRequestBytes`（1 MiB）约束 |
| 作用域 | 列表是应用全局的，不绑定工作区上下文；请求不带 `context`，合并经宿主自己的发布到达每个窗口 |

### 错误

复用既有稳定码，不新增：未知顶层选项 `plugin.host.unsupportedOption`（`-32018`，`details.option`）；条目缺字段、多字段或越界 `plugin.host.invalidParams`（`-32602`）；未授权 `plugin.host.permissionDenied`（`-32010`）；宿主无处理器 `plugin.host.unavailable`（`-32601`）；存储失败 `plugin.host.failed`（`-32603`），原子写入失败保留原列表。旧 Core 在安装时以 `plugin.permission.unknown` 拒绝未知权限。

### 第二个使用场景

任何迁移类插件都用同一方法：VS Code 的最近工作区、其他 JetBrains 产品的最近项目，各自在插件内解析自己的格式，规范化后调用本方法。宿主与 Core 不需要知道来源是谁。

### 契约章节

| 章节 | 内容 |
| --- | --- |
| [Workspace contexts and capability discovery](../../contract/v1/README.md#workspace-contexts-and-capability-discovery) | 方法表、参数、合并、授权与错误 |

### 示例与用例

| 文件 | 内容 |
| --- | --- |
| [`backend/recent-projects-import.plugin.json`](../../contract/v1/fixtures/backend/recent-projects-import.plugin.json) | 声明 `workspace.recentProjects.import` 与 `window.messages` 的后端插件 |
| [`backend/function-protocol.json`](../../contract/v1/fixtures/backend/function-protocol.json) | `hostRequests` 中本方法的转发、授权与拒绝用例 |

---

## English

A plugin can merge the projects another tool recently opened into Lithe's recent projects list. The plugin reads and understands the source tool's record format itself and hands normalized entries to the host; the host owns merging, deduplication, ordering, capacity and persistence, and the plugin never reads or writes the host's history store. The source format, directory discovery and path-macro expansion are the plugin's tool knowledge; Core and the host add no branch per tool name.

| Item | Value |
| --- | --- |
| Host method | `lithe/host/workspace/recentProjects.importEntries`: `{entries: [{path, lastOpenedAt}]}` → `{added, removed}` |
| Capability versions | No new version; the method is added within the existing protocol and discovered through `getCapabilities` |
| API IDs | API-05 (workspace contexts) |
| Permissions | `workspace.recentProjects.import` (a method grant of its own, not granted with the `workspace` service), requires a `backend` declaration |
| Activation events | None dedicated; the backend starts on the plugin's own declaration (such as `onWorkspaceOpen`), and the import is started by the user running a plugin command |
| Lithe desktop | Integration in progress; a host without a registered handler does not list the method in `getCapabilities` |
| Official SDKs | Rust, Go, Node and Java ship the call wrapper in their next release after this extension |

### Request and merge rules

| Part | Rule |
| --- | --- |
| `entries` | 1-1024 objects of exactly two fields each: `path` and `lastOpenedAt` |
| `path` | A non-empty absolute local path of at most 4096 UTF-8 bytes without NUL, on the machine that runs Lithe |
| `lastOpenedAt` | A non-negative integer of Unix milliseconds |
| Merge | A listed path keeps the newer of the two times; a new path is added; the retained list is ordered and capped by the host's capacity |
| Answer | `added` names the newly retained paths, `removed` the paths no longer retained after the merge and the cap; no other history is returned |
| Limits | The whole request also obeys `hostRequestBytes` (1 MiB) |
| Scope | The list is global to the application, not bound to a workspace context; the request names no `context`, and the merge reaches every window through the host's own publication |

### Errors

Existing stable codes are reused, none added: an unknown top-level option is `plugin.host.unsupportedOption` (`-32018`, `details.option`); an entry with a missing, extra or out-of-range field is `plugin.host.invalidParams` (`-32602`); no grant is `plugin.host.permissionDenied` (`-32010`); a host without a handler is `plugin.host.unavailable` (`-32601`); a storage failure is `plugin.host.failed` (`-32603`), and the atomic write keeps the previous list on failure. An older Core refuses the unknown permission at install with `plugin.permission.unknown`.

### A second use case

Any migration plugin uses the same method: VS Code's recent workspaces, other JetBrains products' recent projects, each parsing its own format inside the plugin and calling this method with normalized entries. The host and Core need not know which tool the entries came from.

### Contract sections

| Section | Content |
| --- | --- |
| [Workspace contexts and capability discovery](../../contract/v1/README.md#workspace-contexts-and-capability-discovery) | Method table, params, merge, grant and errors |

### Examples and cases

| File | Content |
| --- | --- |
| [`backend/recent-projects-import.plugin.json`](../../contract/v1/fixtures/backend/recent-projects-import.plugin.json) | A backend plugin declaring `workspace.recentProjects.import` and `window.messages` |
| [`backend/function-protocol.json`](../../contract/v1/fixtures/backend/function-protocol.json) | Forward, grant and refusal cases of the method in `hostRequests` |