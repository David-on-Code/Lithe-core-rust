# Agent / Agents

[中文](#中文) · [English](#english)

## 中文

插件可以把用户自己安装、自己登录的 Agent 命令行工具接进 Lithe。插件只声明这个 CLI 是哪个工具、可以用哪几种形式运行、会话文件放在哪里；Core 启动和回收 CLI 进程，插件后端只在 CLI 自己的协议和 Lithe 的会话事件之间翻译。插件拿不到 CLI 的凭据，启动结果不能带环境变量；只有用户的操作能开始会话、发送提示、回答权限请求和修改会话设置。

| 项目 | 内容 |
| --- | --- |
| 清单字段 | `agents[]`：`{id, displayName, icon?, tool, native?, acp?, terminal?, update?, sessionSources?, configuration?}`，每个插件最多 8 个 |
| 能力版本 | `agents` 0；有 Agent 声明 `native`、`sessionSources` 或带 `read`、`providers` 的 `configuration` 时还需要 `backend` 0。`configuration`、`agents.configuration`、`native.imageTypes`、提示附件、`configuration.providers` 和 `agentLibrary.read` 的筛选排序参数是 `agents` 0 内的补充，不认识它们的 Core 拒绝这样的清单、带 `attachments` 的 `agents.prompt` 和带筛选参数的 `agentLibrary.read`，也不回答 `agentProviders.*`。见[版本对照](../capabilities-and-versions.md#能力版本requires) |
| API 编号 | API-45 |
| 权限 | `agents.run`（有 Agent 就必须声明）；`agents.native`（有 `native`）；`agents.sessions.read`（有 `sessionSources`）；`agents.configuration`（有 `configuration`）；`agents.usage.read`（读用量汇总，需要后端，没有 Agent 的插件也可以声明）。多声明或少声明都会被拒绝 |
| 激活事件 | 声明了 `native`、`sessionSources` 或带 `read`、`providers` 的 `configuration` 的 Agent 必须有 `onAgent:<id>`，其他 Agent 不能有 |
| 后端启动 | 只有终端形式的 Agent 不需要后端 |
| 官方 SDK | [Rust](../../sdk/rust/README.md#native-agent-sessions)、[Go](../../sdk/go/README.md#native-agent-sessions)、[Node.js](../../sdk/node/README.md#native-agent-sessions)、[Java](../../sdk/java/README.md#native-agent-sessions) 的 `main` 源码都有原生会话接口（`onAgentSessions`，Rust 是 `on_agent_sessions`）和 `agents` 宿主服务（`write`、`report`、`usage`），随各 SDK 的下一次发布提供；已发布的 SDK 版本没有。`configuration` 的 `read`、`edit` 和 `providers` 的 `read`、`edit` 都是普通插件函数，任何 SDK 版本都能注册，见各 SDK 的 Agent configuration functions 一节 |
| 安装审查 | 每种运行形式列成一条 `agent` 程序，每个会话来源列成一条 `agentSessions` 程序，声明了 `configuration` 的 Agent 列成一条 `agentConfiguration` 程序，用户安装前看到 CLI 会被怎样运行、哪些目录和文件会被读取或修改 |
| Lithe 桌面端 | 接入中，尚未声明 `agents` |

### 运行形式

| 形式 | 谁做什么 |
| --- | --- |
| `native` | Core 调用后端函数拿到命令行（只能是 `{executable: {kind: "tool", tool}, arguments}`，不能带环境变量），自己启动 CLI；CLI 的标准输出经 `lithe/host/agents/didOutput` 交给后端，后端用 `lithe/host/agents/report` 报告会话事件，用 `lithe/host/agents/write` 写 CLI 的标准输入；后端报告的 `configOptions`（模型、推理等级、模式）由用户在宿主里切换，经 `lithe/host/agents/didSetConfigOption` 交回后端；提示可以带用户选择、粘贴或拖入的文件、文件夹和图片：Core 像 ACP 客户端一样只传路径、不限大小，按文件开头字节把 Agent 在 `native.imageTypes` 里声明的类型当作图片，其余都当作文件链接，经 `lithe/host/agents/didPrompt` 的 `attachments` 交给后端；后端把图片按 CLI 自己的格式传给它，把文件链接以 `[@名称](file:///…)` 写进提示正文 |
| `terminal` | 宿主在终端里用声明的参数运行 CLI，用的是 CLI 自己的交互界面；可选的 `resumeArguments` 声明怎样继续一条已记录的会话（参数里的 `${sessionID}` 换成会话 ID） |
| `acp` | 版本 0 只校验、列入审查和目录，不运行 Agent Client Protocol 客户端；只提供 ACP 的 Agent 应同时声明 `terminal` |
| `update` | 用户确认命令行后，用声明的参数运行 CLI 的自更新命令 |

工具一律来自插件的 `requiresTools`：宿主发现并探测版本，会话运行的始终是用户装好的那份 CLI，插件不能指定路径。会话只在可信的本地工作区运行，远程工作区按 API-40 拒绝。

### 进行中的输入、队列和问答

Core 区分三种输入：默认 `send` 在空闲且队列为空时开始新轮，`queue` 排到下一轮，`steer` 携带 `expectedTurn` 补充当前轮。插件先根据 CLI 的真实能力报告 `interactionCapabilities`；没有报告的能力默认关闭。立即补充必须等 CLI 确认后报告 `inputResolved`，拒绝时由 Core 把原输入交回宿主草稿，不把一次普通写入当作接收成功。

队列是 Core 内存中的 FIFO，最多 8 条、正文与附件元数据合计 4 MiB。成功结束自动推进，失败或停止保留并暂停；用户用 `agents.updateQueue` 移除或继续。`agents.cancel` 先进入 stopping，等真实 `turnEnded`，停止与完成竞争时仍保持队列暂停。宿主直接显示 Core 的 `interactionState`，不在界面维护第二套可用性规则。

支持提问的插件用 `questionRequested` 报告普通文本问题及不透明选项 ID，最多 8 批、每批 8 题、每题 16 选项。`agents.respondQuestion` 校验单选、多选、允许的文字及取消操作，然后通过 `didAnswerQuestion` 发给插件。四语 SDK 在处理器真正交付后报告 `questionAnswered`，失败保留请求和用户草稿供重试；插件不要重复确认。秘密输入不得转成普通文本提问。

本次扩展仍是 API-45 / `agents` 0 / `litheFunctions` 0。首个支持这些交互的 Core revision 和桌面版本尚未发布；旧 Core 严格拒绝新字段和事件，插件不能仅凭能力版本 0 推断支持。字段、失败分类与日志归属见[正式契约](../../contract/v1/README.md#native-sessions)。四语 SDK 读取[同一组通知用例](../../contract/v1/fixtures/agents/native-session.json)，Core 和宿主读取[同一组应用交互用例](../../../../rust/fixtures/agents/turn-interaction-v1.json)。

### 会话记录与用量

- 用户逐个 Agent 同意后，Core 才读取 `sessionSources` 声明的目录：只读匹配 `include` 的普通文件，不跟随符号链接；后端的 `scan` 函数把新增的行变成记录，`read` 函数把记录的范围变成标题或消息。
- Core 缓存记录，负责列表、全文搜索和统计；缓存不存正文，可以删除重建。
- `lithe/host/agents/usage` 按小时、天、Agent 或模型汇总用户已开启记录的 Agent 的用量，并带上最近的额度窗口。它只给数字和模型名，不含对话正文、标题、会话 ID 或工作目录，适合做跨 Agent 的统计和额度面板。
- `agentSessions.calls` 按时间倒序分页列出 `scan` 报告的每一次调用，带所属 Agent 和调用本身（模型、令牌数等），以及 Core 算出的费用、缓存命中率和速度，供用量页的请求列表和详情使用；不含正文。
- 在终端继续一条会话：插件在 `terminal.resumeArguments` 里声明恢复参数（如 `["--resume", "${sessionID}"]`），列表里的会话带 `resumable`。宿主调用 `agentSessions.resume` 拿到参数、工作目录和按 POSIX shell 或 PowerShell 转义好的可复制命令行，再用已有的终端形式运行；需要 `agents.run`。Core 只接受由字母、数字和 `.`、`_`、`:`、`-` 组成、不以 `-` 开头的会话 ID，会话文件里的 ID 不会变成 CLI 选项或 shell 语法。
- `agentSessions.export` 把一条会话导出为 Markdown：用户消息、回复、每次工具调用一行和时间，不含思考和工具输出；`maxBytes` 限制大小，`keep` 选择保留开头还是结尾。标题、表头和省略提示等文字全部由宿主在必填的 `labels` 里按界面语言传入，Core 不带默认文字。换一个 Agent 继续时，宿主导出（保留结尾），用 `agents.start` 启动另一个 Agent，再用第一条 `agents.prompt` 把内容发过去。
- 子代理明细：插件的 `scan` 在请求带 `threads: true` 时报告 `threads`（子代理的线程 ID、上级线程、类型、开始时间和任务所在的范围），调用用 `threadID` 指明所属线程。`agentSessions.subagents` 把两者合起来，给出每个子代理的调用和用量；插件什么都不报告时返回空列表。Core 不认识任何 Agent 的子代理格式。
- 列表的 `counts` 给每个目录分组标出 `category`：磁盘或共享的根目录（`root`）、临时目录（`temporary`，macOS、Linux、Windows 的临时目录规则都适用）、主目录下以 `.` 开头的隐藏文件夹（`hidden`），供宿主把它们归到“其他文件夹”。
- `agentSessions.search` 带 `snippets: true` 时，每个命中带 `snippet`（第一个命中词前 36 个字符到后 120 个字符，截断处加 `…`）和 `snippetMatches`（片段内命中词的 UTF-8 字节区间，多词、不分大小写、重叠合并），匹配规则与搜索索引一致；超过读取上限的命中不带片段，不报错。
- 以上操作对 Agent 的会话文件都只读：Core 不删除、不移动、不改写它们。
- 连续浏览正文用 `agentSessions.page`，按返回的字节边界向前或向后读取。恢复会话前先同步并固定 `readBytes`，历史与新的会话事件分别保存，避免把旧提示误当成新轮次。Core 向普通 `read` 函数传 `messageIDs: true` 时，插件可返回稳定的消息 `id` 来识别同一消息的镜像；省略或为 `false` 时不得返回 `id`，保证旧 Core 仍接受原来的结果。没有稳定标识的格式省略 `id`，不按文本去重。四语 SDK 的普通 JSON 函数处理器直接支持这个可选参数。参见 [读取样例](../../contract/v1/fixtures/agents/record-read.json)。

### 资源库：指令、技能、MCP 服务器与 Hooks

宿主的 Agent 资源库把指令、技能、MCP 服务器和 Hooks 存一份，用户按 Agent 开关后，Core 写进每个 CLI 自己的配置。插件只声明 `configuration`：

- `instructions`、`skills`：CLI 读取的用户指令文件和用户技能目录。Core 自己读写它们：指令文件里 Core 只写自己的一块（见下面的“指令文件”），块外的文字都是用户的、逐字节保留；技能以符号链接放进技能目录，资源库外的技能只显示、不改。
- `files` 和 `read`、`edit`：保存 MCP 服务器和 Hooks 的 CLI 配置文件。只有后端认识它们的格式：`read` 报告文件里有哪些服务器和 Hooks（环境变量和请求头只给名称），`edit` 只改 Core 给的暂存副本，并保留文件里其他内容；Core 校验后用原子替换写回，文件在此期间被改动就拒绝。`edit` 回答没有改动（或副本和文件一样）时不写文件，但 Core 会用文件的新副本再读一遍，确认文件里确实已经是要求的状态，否则是 `agentLibrary.editNotApplied`，插件忽略改动不能当成“已经是这样”。
- CLI 自己装的内容（比如 CLI 插件带来的 MCP 服务器、Hooks 和技能）标为 `origin: "agent"`，宿主只显示、不改。
- 宿主按插件声明的 `displayName` 和 `icon` 显示每个 Agent，不按名字特殊处理。

所有改动都只能由用户的操作发起；Core 只读写声明的路径；插件没有获得 `agents.configuration` 授权时，它的 Agent 以 `mayConfigure: false` 列出，Core 什么都不读、不改。Core 替换指令文件或配置文件之前都先备份，见下面的“修改前备份与恢复”。命令见 Rust Core API 的 `agentLibrary.*`。

`agentLibrary.read` 可以带可选参数 `query`（名称、描述等文字，忽略大小写）、`agent` 加 `presence`（`present` 或 `missing`，两者一起给）和 `sort`（`name` 或 `agentCount`）。不带参数时结果和以前完全一样；带了参数，资源库本身仍完整返回（`save` 要整份替换），另加 `matches`，按顺序列出留下的 MCP 服务器名、Hook `id` 和技能名。

### 指令文件

资源库可以有多套指令（最多 64 套），每套有自己的开关 `on` 和 Agent 列表 `agents`（空表示所有 Agent）。一个 Agent 拿到的指令是：按 `sets` 顺序、开着且给它的每一套的文字，再加上该 Agent 的 `extra`，各段之间空一行，末尾一个换行。旧资源库用 `active` 指定唯一一套，Core 读取时把它换成“这一套开、其余关”，拼出来的指令逐字节不变；`read` 不再回答 `active`，`save` 带 `active` 以 `agentLibrary.invalidLibrary` 拒绝。

- **只写自己的块**：Core 在指令文件里只写 `<!-- lithe:begin (written by Lithe from the agent library) -->` 和 `<!-- lithe:end -->` 之间的内容。块外每一行都是用户的，逐字节保留，只把紧挨块的空行收成一行；新块放在用户文字之后；多出来的块和落单的标记行会被清掉；指令为空时去掉整块。资源库文字里的 `<!-- lithe:` 写成 `<!-- lithe :`，不会提前结束块。重复写入不会让文件变大。
- **状态**：`agentLibrary.read` 的 `instructions` 是 `{path, state, ownLines?}`，`state` 为 `absent`、`noBlock`、`current`、`stale`（资源库变了，或块不止一个）、`edited`（块里有不是 Lithe 写的内容）、`tooLarge`、`unreadable`（读不了或不是 UTF-8）；`ownLines` 是块外用户自己文字的行数。
- **保存后同步**：`save` 存下资源库后，Core 给每个跟随资源库（`enabled`）的 Agent 写块，回答 `instructions`：每个 Agent 一条 `{agent, result, reason?}`，`result` 为 `written`、`unchanged`、`skipped`（`edited` 的块不覆盖，或未授权、没有指令文件）或 `failed`（`reason` 是拒绝码）。一个 Agent 失败不影响别的，资源库照样保存。
- **覆盖被改的块**：`apply` 的 `{category: "instructions", op: "write", replace?}` 写单个 Agent；块被用户改过时要 `replace: true`，否则 `agentLibrary.otherInstructions`。
- **旧文件迁移**：旧 Core 整份写过、内容和记录的哈希一致的文件，下次写入时整份换成块；其余没有块的文件都当作用户文字，块直接追加在后面，不用确认。
- **并入资源库**：`apply` 的 `{category: "instructions", op: "import", id, name?, revision, replace?}` 把块外的用户文字移进资源库：带 `name` 是新建一套（只给这个 Agent；`id` 已存在是 `agentLibrary.setExists`），不带是追加到已有的那一套（不存在是 `agentLibrary.unknownItem`，已经包含同样文字就不重复）。Core 先备份文件，再让文件只剩块，然后保存资源库；资源库存不下就把文件放回。回答 `{changed, revision, instructions}`，`instructions` 同 `save`。
- **恢复后不再跟随**：`agentProviders.restore` 放回指令文件时，同时把该 Agent 的 `enabled` 关掉（回答 `unfollowed: true`），以免下次保存又把块写进恢复的文件。

详见[契约](../../contract/v1/README.md#instruction-files)。

### 模型与模型供应商

`configuration` 里再声明 `providers: {read, edit?, operations?, listKeptBy?, editsHeaders?, probe?, probes?}`，宿主就能显示 CLI 当前用的模型、可用的模型供应商、配置档和登录账号标签，并让用户修改。它和 MCP 服务器、Hooks 共用 `files`、`agents.configuration` 授权和暂存副本流程：

- `read` 报告 `litheAgentProviders` 快照，每个值带来源层（`user`、`profile`、`default`、`environment`）和来源文件或变量名；`edit` 只改 Core 给的暂存副本，Core 再读一遍副本确认改动生效后原子替换；`edit` 回答没有改动时，Core 同样确认文件里已经是要求的状态，否则是 `agentProviders.editNotApplied`。
- `operations` 列出 `edit` 支持的操作（`addProvider`、`updateProvider`、`removeProvider`、`setProviderEnabled`、`setModel`、`setEffort`、`setSpeed`、`setModelMenu`、`setProvider`、`setProfile`）；没列出的操作 Core 在调用插件前就以 `agentProviders.unsupportedOperation` 拒绝。
- **密钥只写不读**：`addProvider`、`updateProvider` 可以带 `key`（1–1024 字节，不含控制字符和换行，否则 `agentProviders.invalidKey`），`updateProvider` 可以带 `clearKey: true`，两者同时给是 `agentProviders.invalidChange`，都不给就保留原来的密钥。Core 只在内存里把密钥交给插件的 `edit`，任何回答、日志、事件和错误都不带它；读取只回答 `keySet` 表示有没有密钥。密钥的环境变量名 `keyVariable`、请求头和查询参数只给名字，快照里没有能放值的字段，多一个字段整份拒绝。CLI 把端点写在设置文件的环境变量块里时，插件把它报成该供应商的 `baseUrl`，块里其他变量只把名字放进 `environmentNames`。
- 端点只能是不带用户名、密码、查询和片段的 `http`/`https` 地址；名称、列表都有上限。
- 插件不得读取 CLI 的凭据文件（如 `auth.json`、`.credentials.json`）和系统钥匙串，账号标签只来自不含凭据的设置或 CLI 命令。
- 被环境变量覆盖的当前模型、供应商或配置档改文件不会生效，Core 以 `agentProviders.overridden` 拒绝；CLI 内置的供应商只显示，不能改或删。
- **由 Lithe 保存供应商列表**：配置里只能放一个自定义端点的 CLI，插件声明 `listKeptBy: "lithe"`。Core 把用户保存的供应商 `{id, name, baseUrl, protocol?, model?}` 和“插件是否存了密钥”记在资源库目录的 `saved-providers.json`（仅所有者可读写，不含密钥）；密钥由插件用 `lithe/host/credentials/set|get|delete`（`credentials.store` 权限）存在自己的命名空间。读取时正在用的自定义供应商按 `baseUrl` 对上已保存的供应商，没在用的已保存供应商以 `origin: "lithe"` 追加。重复的 ID 是 `agentProviders.providerExists`，重复的端点是 `agentProviders.endpointExists`，删正在用的供应商是 `agentProviders.activeProvider`。Core 先存列表再调用插件，插件失败就把列表恢复原样。
- **备份与恢复**：`apply` 替换文件前先备份，和资源库的改动共用同一份备份，见下面的“修改前备份与恢复”。
- **模型清单**（`agents` 0 内的补充）：插件可以在 `read` 的快照里列出这个 Agent 能用的模型 `models`（每项 `{id, name?, provider?, efforts?, defaultEffort?, speeds?, defaultSpeed?, contextWindow?, description?}`，最多 512 个），以及 CLI 提供的推理强度 `efforts`、速度档 `speeds`（如普通速度和快速模式，各最多 16 个）和正在用的 `effort`、`speed`。插件不列，就什么都没有：宿主和 Core 不内置任何模型名单。
  - **选择**：`setModel` 可以同时带 `effort`、`speed`（插件也声明了 `setEffort`、`setSpeed` 时），另有 `setEffort`、`setSpeed`，都写进 `targets.model` 那个文件。有清单时，Core 先检查值在清单里（`agentProviders.unknownModel`、`unknownEffort`、`unknownSpeed`），再按插件给的组合规则检查：模型列出的 `efforts`、`speeds` 才能用，换模型时保留下来的强度和速度也要新模型支持（来源层是 `default` 的跟着模型走，不检查），否则 `agentProviders.unsupportedCombination`，都不调用插件。
  - **显示开关**：`agentProviders.showModels {agent, show?, hide?}`（只接受用户发起的请求）切换某些模型在 Lithe 选择器里是否显示。Core 把隐藏的模型按隐藏顺序记在资源库目录的 `models.json`（仅所有者可读写，不含机密），`read` 给每个列出的模型加 `shown`。默认全部显示，插件新加的模型也显示；插件去掉的模型不再列出，但它的隐藏记录保留，再出现时仍隐藏；每个 Agent 最多 1024 条记录，超出时先丢最早的、已不在清单里的。Core 用最近一次读到的清单检查开关，不必每次问插件。
  - **CLI 自己的模型菜单**：插件声明 `setModelMenu` 时，开关变化后 Core 把显示的模型（按插件的顺序）用 `{op: "setModelMenu", models}` 经暂存副本交给插件写进 `targets.modelMenu` 那个文件，重读的 `modelMenu` 必须正好是这些模型，插件写失败就把开关恢复原样；不声明时开关只影响 Lithe 自己的选择器。宿主不能直接发 `setModelMenu`（`agentProviders.invalidChange`）。
  - **整组读出与写回**：`agentProviders.readModelSettings {agent}` 回答 `{settings: {hidden, model?, effort?, speed?}}`，`agentProviders.applyModelSettings {agent, settings}`（只接受用户发起的请求）原样写回：先把要改的模型、强度、速度全部按 `apply` 的规则检查一遍，有一个不行就什么都不改，再依次修改、替换隐藏记录并让 CLI 菜单跟上。以后的“方案”保存和切换的就是这一组。
- **供应商预设**（`agents` 0 内的补充）：插件可以在 `read` 的快照里列出 `presets`，即 CLI 能连、插件已经知道的供应商（每项 `{id, name, description?, kind?, baseUrl?, protocol?, model?, keyVariable?, keyOptional?, headerNames?, keysUrl?}`，最多 128 个，ID 不重复）。`kind` 是 `vendor`（模型厂商）、`relay`（转售多家模型的服务）或 `local`（本机上的服务）；没有 `baseUrl` 的预设由用户填自己的地址；`keysUrl` 是创建密钥的网页，只在用户点击时用浏览器打开；`listKeptBy: "lithe"` 时预设不能带 `keyVariable`。违反规则时整份快照按 `agentProviders.invalidSnapshot` 拒绝。插件不列就是空的，宿主和 Core 不内置任何供应商名单或地址。用户选中预设后，宿主照常发 `addProvider`（带用户确认过的字段、填写的密钥和请求头），Core 不记录供应商来自哪个预设。
- **请求头**（`agents` 0 内的补充）：插件报告供应商的请求头时，可以只给 `headerNames`，也可以给 `headers: [{name, valueSet?, variable?}]`（最多 64 个），同一个供应商只能给其中一种；`valueSet` 表示配置里有没有值，值本身从不报告。插件的 `edit` 能保存请求头时声明 `editsHeaders: true`（只能配 `listKeptBy: "cli"`，Lithe 不替自己保存的供应商存请求头的值）。这时 `addProvider`、`updateProvider` 可以带 `headers: [{name, value?}]`，表示改动后的完整列表：带 `value` 的用新值；不带的按名字（不区分 ASCII 大小写）保留原值，原来没有就是 `agentProviders.unknownHeader`；没列的删除；不带 `headers` 就全部保留。最多 64 个，名字不能重复，也不能是 HTTP 客户端自己设置的头（如 `Host`、`Content-Length`），值 1–8192 字节、不含控制字符，否则 `agentProviders.invalidHeaders`；没声明 `editsHeaders` 时带 `headers` 是 `agentProviders.unsupportedOperation`。请求头的值和密钥一样只写不读，只在内存里交给插件的 `edit` 和 `probe`。
- **联网探测**（`agents` 0 内的补充）：插件声明探测函数 `probe` 和它支持的 `probes`（`fetchModels`、`testConnection`）后，用户点击时宿主可以发 `agentProviders.fetchModels` 获取供应商提供的模型列表，或发 `agentProviders.testConnection` 用协议最小的请求测试端点、密钥和模型。请求由插件后端用自己的 HTTP 客户端发出，Core 不联网、不读密钥。Core 只检查请求来自用户（`agentLibrary.userActionRequired`）、插件声明了这项探测（`agentProviders.unsupportedProbe`）、字段和端点合法、供应商存在（`agentProviders.unknownProvider`、`agentProviders.noEndpoint`），再把补全后的供应商、用户填写的密钥和请求头、时间预算 `timeoutMilliseconds`（20 秒）和回答大小上限 `maximumResponseBytes`（模型列表 8 MiB、连接测试 64 KiB）交给插件，最多等 30 秒。插件只访问端点的同一来源、不跟随重定向，使用 CLI 会用的代理和证书。回答只有封闭的结果类别 `category`（`ok`、`unauthorized`、`notFound`、`rateLimited`、`requestRejected`、`serverError`、`redirected`、`invalidResponse`、`responseTooLarge`、`timeout`、`dnsFailed`、`connectFailed`、`tlsFailed`、`noKey`、`unsupported`）、HTTP 状态 `status`、服务端错误码 `code`、耗时 `durationMs` 和模型列表 `models`，没有放文字的字段，服务端的消息不会到宿主，宿主按类别显示自己的文案。连接失败是结果，不是拒绝；调用失败是 `agentProviders.probeFailed`，回答不合规是 `agentProviders.invalidProbeAnswer`。探测不保存任何东西，也没有后台轮询。

命令是 `agentProviders.read {agent?}`、`agentProviders.apply {agent, change}`、`agentProviders.restore {agent, discardLaterChanges?}`、`agentProviders.showModels {agent, show?, hide?}`、`agentProviders.readModelSettings {agent}`、`agentProviders.applyModelSettings {agent, settings}`、`agentProviders.fetchModels {agent, provider, key?, headers?}` 和 `agentProviders.testConnection {agent, provider, key?, headers?}`，字段、拒绝码和完整示例见[契约](../../contract/v1/README.md#models-and-providers)，模型清单的规则见[契约的 Listed models](../../contract/v1/README.md#listed-models)，预设、请求头和探测见契约的 [Provider presets](../../contract/v1/README.md#provider-presets)、[Request headers](../../contract/v1/README.md#request-headers) 和 [Probes](../../contract/v1/README.md#probes)，示例数据见 `fixtures/agents/model-catalog.json` 和 `fixtures/agents/provider-probes.json`。

### 修改前备份与恢复

Core 替换 Agent 的任何一个文件之前，都先把它备份到资源库目录的 `backups/` 下（目录 `0700`、文件 `0600`），不管是哪条命令改的：`agentProviders.apply` 改的声明文件、`agentLibrary.apply` 为 MCP 服务器和 Hooks 改的声明文件、`agentLibrary.apply` 的写入和并入、`agentLibrary.save` 之后的同步改动的指令文件（包括用户确认 `replace: true` 覆盖被改过的块的那一次）。技能的符号链接不覆盖、不删除 Agent 自己的内容，不备份，恢复时也不动。备份不成功就不改文件，两条命令都以 `agentProviders.backupFailed` 拒绝。

- **一个文件一份基线**：基线是“自上次恢复以来 Lithe 第一次修改前的原样”（或“原来不存在”），无论资源库还是供应商先改到这个文件，都只存这一次，之后的修改不会替换它；例如 CLI 把 MCP 服务器和模型供应商放在同一个文件里时也是如此。另外保留 Lithe 最后一次写入内容的 SHA-256 和最近 20 份历史。备份是逐字节副本，可能含密钥，只存在本机 Lithe 数据目录，不进日志、不发给插件或宿主。
- **状态**：有备份时，`agentLibrary.read` 的每个 Agent 和 `agentProviders.read`（只列声明了 `providers` 的 Agent）都带同一个 `backup: {savedAtMs, modifiedSince}`：最早基线的保存时间，以及备份过的文件现在是否和 Lithe 最后写入的不一样（文件不见了或读不出也算改过）。
- **恢复**：`agentProviders.restore {agent, discardLaterChanges?}` 只接受用户发起的请求，接受任何声明了 `configuration` 且已授权的 Agent，不要求声明 `providers`。它把备份过的每个文件放回基线，原来不存在的就删掉；没有备份是 `agentProviders.noBackup`，Lithe 最后一次写入后文件又被改过、且没给 `discardLaterChanges: true` 是 `agentProviders.changedSinceApply`（都不写任何文件），写不回去是 `agentProviders.restoreFailed`。
- **恢复后状态与磁盘一致**：放回指令文件之前，Core 先忘掉“最后写入块的内容哈希”，并把该 Agent 的 `enabled` 关掉，回答 `{restored: true, unfollowed}`；`unfollowed` 表示这次恢复是否让 Agent 不再跟随资源库（没放回指令文件、原本就不跟随，或 `library.json` 读不了时为 `false`）。恢复后 `instructions.state` 只按文件实际内容显示；用户重新打开跟随后，块追加在恢复的文字之后，恢复的文件里不是 Lithe 写的块算 `edited`。MCP 服务器和 Hooks 的状态按恢复后的文件读取。资源库的其他内容、Lithe 保存的供应商列表和插件保存的密钥都不变。
- 资源库改动的备份、`agentLibrary.read` 的 `backup` 和不声明 `providers` 的 Agent 的恢复是 `agents` 0 内的补充。旧 Core 只备份 `agentProviders.apply` 的改动，`agentLibrary.read` 不带 `backup`，对没有 `providers` 的 Agent 的 `agentProviders.restore` 以 `agentProviders.notDeclared` 拒绝。详见[契约](../../contract/v1/README.md#backups-and-restore)。

### 契约章节

| 章节 | 内容 |
| --- | --- |
| [Agents](../../contract/v1/README.md#agents) | 总览和清单示例 |
| [Agent declarations](../../contract/v1/README.md#agent-declarations) | 字段、限制、安装审查列出的程序 |
| [Agent permissions and activation](../../contract/v1/README.md#agent-permissions-and-activation) | 五个权限、`onAgent:<id>`、拒绝码 |
| [Host commands](../../contract/v1/README.md#host-commands) | 宿主调用的 `agents.*` 命令和事件队列 |
| [Native sessions](../../contract/v1/README.md#native-sessions) | 启动流程、通知、宿主方法、会话事件 |
| [Session records](../../contract/v1/README.md#session-records) | 会话来源、`scan` 与 `read` 函数、汇总和拒绝码 |
| [Agent configuration](../../contract/v1/README.md#agent-configuration) | `configuration` 声明、资源库的存储、命令和筛选、`read` 与 `edit` 函数、限制和拒绝码 |
| [Instruction files](../../contract/v1/README.md#instruction-files) | 指令文件里 Lithe 的块、状态、保存后同步、并入资源库和已有数据的迁移 |
| [Models and providers](../../contract/v1/README.md#models-and-providers) | `configuration.providers`、`agentProviders.*` 命令、快照与修改、隐私规则和拒绝码 |
| [Backups and restore](../../contract/v1/README.md#backups-and-restore) | 资源库和供应商修改前的备份、`backup` 状态、`agentProviders.restore` 与拒绝码 |
| [Privacy and logging](../../contract/v1/README.md#privacy-and-logging) | 日志只记 ID 和元数据，不读凭据文件 |
| [Limits of version 0](../../contract/v1/README.md#limits-of-version-0) | 不运行 ACP 客户端，只在可信本地工作区运行 |
| [Rust Core API：Commands](https://github.com/Lithe-IDEA/Lithe-core-rust/blob/main/rust/contracts/rust-core-api.md#commands) | `agents.*`、`agentSessions.*`、`agentLibrary.*` 与 `agentProviders.*` 命令（Rust Core API 文档） |

### 示例与用例

| 文件 | 内容 |
| --- | --- |
| [`agents/agents.plugin.json`](../../contract/v1/fixtures/agents/agents.plugin.json) | 一个带原生会话、终端形式、更新命令、一个会话来源和一份资源库配置声明的 Agent |
| [`agents/terminal-agent.plugin.json`](../../contract/v1/fixtures/agents/terminal-agent.plugin.json) | 只有终端形式、不需要后端的 Agent |
| [`manifest/invalid-manifests.json`](../../contract/v1/fixtures/manifest/invalid-manifests.json) | 以这两个清单为基础的拒绝用例 |
| [`agents/native-session.json`](../../contract/v1/fixtures/agents/native-session.json) | 原生会话通知和每个会话的处理器依次收到的调用、启动或提示失败时报告的 `turnEnded`、`agents` 宿主方法的请求；四个 SDK 的测试都用它 |
| [`folder-categories-v1.json`](../../../../rust/fixtures/agents/folder-categories-v1.json) | 会话目录分组 `category` 的用例：macOS、Linux 和 Windows 三种路径形式的根目录、临时目录和隐藏文件夹 |

---

## English

A plugin can connect an agent command-line tool that the user installed and signed in to themselves. The plugin declares only which tool the CLI is, the forms it can run in, and where it keeps its session files. Core starts and reaps the CLI process; the plugin backend only translates between the CLI's own protocol and Lithe's session events. The plugin never gets the CLI's credentials, and a launch answer cannot carry environment variables. Only the user's actions start a session, send a prompt, answer a permission request, or change a session setting.

| Item | Value |
| --- | --- |
| Manifest field | `agents[]`: `{id, displayName, icon?, tool, native?, acp?, terminal?, update?, sessionSources?, configuration?}`, at most 8 per plugin |
| Capability versions | `agents` 0, and also `backend` 0 when an agent declares `native`, `sessionSources` or a `configuration` with `read` or `providers`. `configuration`, `agents.configuration`, `native.imageTypes`, prompt attachments, `configuration.providers` and the filter and sort parameters of `agentLibrary.read` were added within `agents` 0; a Core that does not know them refuses such a manifest, an `agents.prompt` with `attachments` and an `agentLibrary.read` with filters, and answers no `agentProviders.*` command. See [versions](../capabilities-and-versions.md#capability-versions-requires) |
| API IDs | API-45 |
| Permissions | `agents.run` (required whenever there are agents); `agents.native` (with `native`); `agents.sessions.read` (with `sessionSources`); `agents.configuration` (with `configuration`); `agents.usage.read` (reads usage totals, needs a backend, and may be declared by a plugin without agents). Declaring one too many or one too few is refused |
| Activation events | An agent that declares `native`, `sessionSources` or a `configuration` with `read` or `providers` needs `onAgent:<id>`; other agents may not have one |
| Backend launch | A terminal-only agent needs no backend |
| Official SDKs | The [Rust](../../sdk/rust/README.md#native-agent-sessions), [Go](../../sdk/go/README.md#native-agent-sessions), [Node.js](../../sdk/node/README.md#native-agent-sessions), and [Java](../../sdk/java/README.md#native-agent-sessions) SDK sources on `main` have the native session interface (`onAgentSessions`, `on_agent_sessions` in Rust) and the `agents` host service (`write`, `report`, `usage`), shipping in each SDK's next release; released SDK versions do not. The `read` and `edit` of `configuration` and of `providers` are ordinary plugin functions any SDK version registers; see each SDK's Agent configuration functions section |
| Install review | Each form is an `agent` program, each session source an `agentSessions` program, and each agent that declares `configuration` an `agentConfiguration` program, so the user sees how the CLI will run and which directories and files will be read or changed before installing |
| Lithe desktop | Integration in progress; does not declare `agents` yet |

### Forms

| Form | Who does what |
| --- | --- |
| `native` | Core calls a backend function for the command line (only `{executable: {kind: "tool", tool}, arguments}`, no environment variables) and starts the CLI itself. The CLI's standard output reaches the backend through `lithe/host/agents/didOutput`; the backend reports session events with `lithe/host/agents/report` and writes the CLI's standard input with `lithe/host/agents/write`. The user switches the `configOptions` the backend reports (model, reasoning level, mode) in the host, and the choice reaches the backend through `lithe/host/agents/didSetConfigOption`. A prompt can carry the files, folders and images the user picked, pasted or dropped: like an ACP client, Core hands paths, not bytes, with no size limit, describes a file of a type the agent declares in `native.imageTypes` as an image and every other attachment as a file link, and hands them to the backend in the `attachments` of `lithe/host/agents/didPrompt`; the backend passes images to the CLI in its own form and names file links in the prompt text as `[@name](file:///…)` |
| `terminal` | The host runs the CLI with the declared arguments in a terminal: the CLI's own interactive interface. The optional `resumeArguments` declare how to continue a recorded session (`${sessionID}` in them becomes the session's ID) |
| `acp` | Version 0 validates it and lists it in the review and the catalog, but runs no Agent Client Protocol client; an agent that offers only ACP should also declare `terminal` |
| `update` | After the user confirms the command line, runs the CLI's self-update command with the declared arguments |

The tool always comes from the plugin's `requiresTools`: the host discovers it and probes its version, so a session always runs the CLI the user installed and the plugin cannot name a path. Sessions run only in trusted local workspaces; remote workspaces are refused as API-40 describes.

### Running input, queue and questions

Core distinguishes default `send` (a new turn only when idle with no queued input),
`queue` (a later turn), and `steer` (the current turn, guarded by `expectedTurn`).
The plugin reports only real CLI support through `interactionCapabilities`,
whose absent flags default to false. It reports `inputResolved` only after
the CLI accepts or rejects steering; refusal returns the retained content
to the host draft.

Core's in-memory FIFO holds eight inputs and 4 MiB of text plus attachment
metadata. Completed turns advance it; failure and stop pause and retain it.
The user removes or resumes entries with `agents.updateQueue`. Cancel marks
stopping until a real `turnEnded`; a racing completion cannot resume the
queue. Hosts render Core's `interactionState` action flags.

Plugins supporting questions report `questionRequested` with opaque IDs:
eight pending batches, eight questions per batch, sixteen options per question.
Core validates choices, allowed text and cancellation before
`didAnswerQuestion`. SDKs report `questionAnswered` after handler delivery;
failure retains the question and draft for retry. Handlers must not duplicate
that report. Secret input must never become an ordinary text question.

This extends API-45 / `agents` 0 / `litheFunctions` 0 without new versions.
The first supporting Core revision and desktop release are not published.
Older Core strictly rejects the new fields and events; capability 0 alone
does not establish support. See the [contract](../../contract/v1/README.md#native-sessions),
the [four-SDK notification fixture](../../contract/v1/fixtures/agents/native-session.json),
and the [shared Core/desktop fixture](../../../../rust/fixtures/agents/turn-interaction-v1.json).

### Session records and usage

- Core reads the directories `sessionSources` declares only after the user consents for that agent. It reads only regular files that match `include` and does not follow symbolic links. The backend's `scan` function turns new lines into records, and its `read` function turns recorded ranges into titles or messages.
- Core caches the records and answers lists, full-text search, and statistics. The cache stores no message text and can be deleted and rebuilt.
- `lithe/host/agents/usage` sums the usage of the agents whose records the user enabled, by hour, day, agent, or model, with the latest quota windows. It carries only numbers and model names, never conversation text, titles, session IDs, or working directories, so it suits cross-agent statistics and quota panels.
- `agentSessions.calls` pages through every call `scan` reported, most recent first, with its agent and the call itself (model, tokens and so on), plus the cost, cache hit rate and speed Core derives, for the request list and details of a usage page. It carries no message text.
- To continue a session in the terminal, a plugin declares `terminal.resumeArguments` (for example `["--resume", "${sessionID}"]`), and listed sessions carry `resumable`. The host calls `agentSessions.resume` for the arguments, the working directory and a command line to copy, quoted for a POSIX shell or PowerShell, then runs them through its existing terminal form; it needs `agents.run`. Core accepts only session IDs of letters, digits, `.`, `_`, `:` and `-` that do not start with `-`, so an ID from a session file never becomes a CLI option or shell syntax.
- `agentSessions.export` exports a session as Markdown: the user's messages, the replies, one line per tool call and their times, without thoughts or tool output. `maxBytes` bounds it and `keep` keeps the start or the end. The host passes every word it shows, such as headings, header names and the omission line, in the required `labels`, in the interface language; Core has no default text. To continue with another agent, a host exports (keeping the end), starts the other agent with `agents.start` and sends the text in its first `agents.prompt`.
- Subagents: when the request has `threads: true`, the plugin's `scan` reports `threads` (each subagent's thread ID, parent thread, kind, start and the range of its task), and calls name their thread in `threadID`. `agentSessions.subagents` joins the two and gives each subagent's calls and usage; a plugin that reports neither gives an empty list. Core knows no agent's subagent format.
- With `counts`, each directory group of the list carries `category`: the root of a disk or share (`root`), a temporary directory (`temporary`, by the rules of macOS, Linux and Windows alike) or a hidden folder starting with `.` below a home (`hidden`), so the host can fold them under "other folders".
- With `snippets: true`, each hit of `agentSessions.search` carries `snippet` (36 characters before the first match to 120 after it, with `…` where cut) and `snippetMatches` (UTF-8 byte ranges of the matched words in the snippet, every word, ignoring case, overlaps merged), matched by the search index's own rules; a hit beyond the read bound has no snippet and nothing fails.
- All of these only read the agent's session files: Core never deletes, moves or rewrites them.

### The library: instructions, skills, MCP servers and hooks

The host's agent library keeps one copy of instructions, skills, MCP servers and hooks; once the user turns them on per agent, Core writes them into each CLI's own configuration. The plugin only declares `configuration`:

- `instructions` and `skills`: the user instruction file and the user skills directory the CLI reads. Core reads and writes them itself: in the instruction file it writes only its own block (see "Instruction files" below), and every line outside it is the user's and kept byte for byte; it puts skills into the skills directory as symbolic links. Skills outside the library are shown and never changed.
- `files` with `read` and `edit`: the CLI configuration files that hold MCP servers and hooks. Only the backend knows their format. `read` reports the servers and hooks a file holds (names only for environment variables and headers), and `edit` changes only the staged copy Core gives it and keeps everything else in the file. Core checks the copy and replaces the file atomically, refusing when the file changed meanwhile. When `edit` reports no change (or leaves the copy as the file was), nothing is written, but Core reads a fresh copy of the file and the change must already be there (`agentLibrary.editNotApplied` otherwise), so a plugin that ignores a change cannot pass it off as already made.
- What the CLI installed itself, such as the MCP servers, hooks and skills a CLI plugin brings, has `origin: "agent"`; the host shows it and never changes it.
- The host shows each agent by the `displayName` and `icon` its plugin declares and never special-cases agents by name.

Every change comes only from a user action. Core reads and writes only the declared paths. An agent whose plugin is not granted `agents.configuration` is listed with `mayConfigure: false`, and Core reads and changes nothing of it. Core backs up an instruction or configuration file before replacing it; see "Backups before a change, and restore" below. The commands are the `agentLibrary.*` commands of the Rust Core API.

`agentLibrary.read` takes optional `query` (text in a name, description and so on, ignoring case), `agent` with `presence` (`present` or `missing`, given together) and `sort` (`name` or `agentCount`). Without them the answer is exactly as before; with them the library still comes whole, since `save` replaces all of it, and `matches` lists the kept MCP server names, hook `id`s and skill names in order.

### Instruction files

The library holds up to 64 instruction sets, each with its own switch `on` and agent list `agents` (empty is every agent). An agent's instructions are the text of each set that is on and gives it its text, in `sets` order, then the agent's `extra`, a blank line apart and ending with one line break. An older library named its one set in `active`; Core reads that set as on and every other as off, so the instructions are byte for byte the same. `read` never answers `active`, and a `save` with `active` is refused with `agentLibrary.invalidLibrary`.

- **Only its own block**: Core writes only between `<!-- lithe:begin (written by Lithe from the agent library) -->` and `<!-- lithe:end -->`. Every line outside is the user's and kept byte for byte; only the blank lines next to the block become one. A new block goes after the user's text, extra blocks and stray marker lines are removed, and empty instructions remove the block. A `<!-- lithe:` in the library's text is written `<!-- lithe :`, so it cannot end the block. Writing again never grows the file.
- **State**: `instructions` in `agentLibrary.read` is `{path, state, ownLines?}`, `state` being `absent`, `noBlock`, `current`, `stale` (the library changed, or there is more than one block), `edited` (a block holds text Lithe did not write), `tooLarge` or `unreadable` (cannot be read or is not UTF-8); `ownLines` counts the lines of the user's own text outside the block.
- **Sync after a save**: once the library is saved, Core writes the block of every agent that follows the library (`enabled`) and answers `instructions`, one `{agent, result, reason?}` per agent, `result` being `written`, `unchanged`, `skipped` (an `edited` block is never written over, or the agent is not granted or has no instruction file) or `failed` (`reason` is the refusal code). One agent's failure never affects the others, and the library stays saved.
- **Writing over an edited block**: `apply` with `{category: "instructions", op: "write", replace?}` writes one agent; a block the user edited needs `replace: true`, otherwise `agentLibrary.otherInstructions`.
- **Older files**: a file an older Core wrote whole, whose bytes match the digest it kept, becomes the block alone at the next write; any other file without a block is the user's text, and the block goes after it without asking.
- **Import**: `apply` with `{category: "instructions", op: "import", id, name?, revision, replace?}` moves the user's text outside the block into the library: with `name` into a new set for this agent alone (`agentLibrary.setExists` when `id` is taken), without it to the end of the existing set (`agentLibrary.unknownItem` when there is none; text the set holds already is not added twice). Core backs the file up, leaves only the block in it, then saves the library, and puts the file back when the library cannot be saved. It answers `{changed, revision, instructions}`, `instructions` as for `save`.
- **No longer following after a restore**: when `agentProviders.restore` puts the instruction file back, it also turns the agent's `enabled` off (answering `unfollowed: true`), so the next save does not write the block into the restored file again.

See the [contract](../../contract/v1/README.md#instruction-files).

### Models and model providers

An agent whose `configuration` also declares `providers: {read, edit?, operations?, listKeptBy?, editsHeaders?, probe?, probes?}` lets the host show the model the CLI uses, its model providers, profiles and signed-in account label, and lets the user change them. It shares `files`, the `agents.configuration` grant and the staged-copy flow with MCP servers and hooks:

- `read` reports a `litheAgentProviders` snapshot, each value with its layer (`user`, `profile`, `default`, `environment`) and its source file or variable name; `edit` changes only the staged copy Core gives it, and Core reads the copy back to see the change before replacing the file atomically; when `edit` reports no change, Core likewise sees that the file already holds it, else `agentProviders.editNotApplied`.
- `operations` lists what `edit` does (`addProvider`, `updateProvider`, `removeProvider`, `setProviderEnabled`, `setModel`, `setEffort`, `setSpeed`, `setModelMenu`, `setProvider`, `setProfile`); Core refuses any other with `agentProviders.unsupportedOperation` before calling the plugin.
- **Keys are write-only**: `addProvider` and `updateProvider` may carry a `key` (1–1024 bytes without control characters or line breaks, else `agentProviders.invalidKey`), and `updateProvider` may carry `clearKey: true`; both together are `agentProviders.invalidChange`, and neither keeps the key. Core hands the key in memory to the plugin's `edit` only; no answer, log, event or error carries it, and a read answers only `keySet`, whether there is one. The key's environment variable `keyVariable`, headers and query parameters are names only; the snapshot has no field that could hold a value, and an extra field refuses the whole answer. When the CLI keeps an endpoint in its settings' environment block, the plugin reports it as that provider's `baseUrl` and every other variable of the block by name only, in `environmentNames`.
- An endpoint is an `http` or `https` URL without a user, password, query or fragment; names and lists have upper limits.
- Plugins never read the CLI's credential files (such as `auth.json` or `.credentials.json`) or the system keychain; the account label comes only from settings or CLI commands that carry no credentials.
- A current model, provider or profile an environment variable sets would not change by editing the file, so Core refuses it with `agentProviders.overridden`; providers built into the CLI are shown, never changed or removed.
- **Providers Lithe keeps**: a plugin for a CLI whose configuration holds one custom endpoint declares `listKeptBy: "lithe"`. Core keeps the providers the user saved, `{id, name, baseUrl, protocol?, model?}` and whether the plugin stored a key, in `saved-providers.json` in the library directory (owner-only, never a key); the plugin keeps each key in its own namespace with `lithe/host/credentials/set|get|delete` (the `credentials.store` permission). A read matches the custom provider in use to a saved one by `baseUrl` and appends the saved providers not in use with `origin: "lithe"`. A taken ID is `agentProviders.providerExists`, a taken endpoint `agentProviders.endpointExists`, and removing the provider in use `agentProviders.activeProvider`. Core saves the list before calling the plugin and puts it back when the plugin fails.
- **Backups and restore**: `apply` backs a file up before replacing it, in the same backup the library's changes use; see "Backups before a change, and restore" below.
- **Listed models** (added within `agents` 0): the plugin may list the models the agent offers in the `read` snapshot, `models` (each `{id, name?, provider?, efforts?, defaultEffort?, speeds?, defaultSpeed?, contextWindow?, description?}`, at most 512), with the reasoning efforts `efforts` and speeds `speeds` the CLI offers (such as a normal speed and a fast mode, at most 16 each) and the `effort` and `speed` in use. Without a list from the plugin there is none: neither the host nor Core keeps model names of its own.
  - **Picking**: `setModel` may carry `effort` and `speed` (when the plugin also declares `setEffort` and `setSpeed`), beside `setEffort` and `setSpeed`; all go to the file `targets.model` names. With a list, Core checks that a value is listed (`agentProviders.unknownModel`, `unknownEffort`, `unknownSpeed`) and then the combination rules the plugin gives: only the `efforts` and `speeds` a model lists, and on a model change the effort and speed it keeps must suit the new model too (a value whose layer is `default` follows the model and is not checked); otherwise `agentProviders.unsupportedCombination`, all before the plugin is called.
  - **Show switches**: `agentProviders.showModels {agent, show?, hide?}` (user requests only) shows or hides models in Lithe's pickers. Core records the hidden models, in the order hidden, in `models.json` in the library directory (owner-only, no secrets), and `read` gives each listed model `shown`. Every model is shown by default, including one the plugin adds later; a model the plugin drops is no longer listed but keeps its record, and is hidden again when it comes back; an agent keeps at most 1024 records, dropping the oldest of models no longer listed first. Core checks a switch against the list it read last, without asking the plugin each time.
  - **The CLI's own model menu**: when the plugin declares `setModelMenu`, Core hands the shown models (in the plugin's order) to the plugin as `{op: "setModelMenu", models}` on a staged copy of the file `targets.modelMenu` names after a switch changes; the re-read `modelMenu` must be exactly those models, and when the plugin fails the switches go back. Without it the switches affect only Lithe's pickers. The host cannot send `setModelMenu` itself (`agentProviders.invalidChange`).
  - **Settings as one group**: `agentProviders.readModelSettings {agent}` answers `{settings: {hidden, model?, effort?, speed?}}`, and `agentProviders.applyModelSettings {agent, settings}` (user requests only) writes it back: it checks every model, effort and speed change by the rules of `apply` first, changes nothing when one is refused, then makes them, replaces the hidden records and has the CLI's menu follow. Model plans will save and switch this group.
- **Provider presets** (added within `agents` 0): the plugin may list `presets` in the `read` snapshot, the providers its CLI can reach that the plugin knows (each `{id, name, description?, kind?, baseUrl?, protocol?, model?, keyVariable?, keyOptional?, headerNames?, keysUrl?}`, at most 128, IDs unique). `kind` is `vendor` (the models' own maker), `relay` (a service that resells the models of many makers) or `local` (a server on the user's machine); a preset without `baseUrl` is reached at an address the user gives; `keysUrl` is the page where the user makes a key, opened in the browser only on the user's click; with `listKeptBy: "lithe"` a preset names no `keyVariable`. A preset that breaks a rule refuses the whole snapshot as `agentProviders.invalidSnapshot`. Without a list from the plugin there is none: neither the host nor Core keeps provider lists or addresses of its own. When the user picks a preset, the host sends an ordinary `addProvider` (the fields the user confirmed, the key and the headers the user typed); Core records no link between a provider and a preset.
- **Request headers** (added within `agents` 0): the plugin reports a provider's request headers either as `headerNames`, names only, or as `headers: [{name, valueSet?, variable?}]` (at most 64), never both for one provider; `valueSet` is whether the configuration holds a value, and the value is never reported. A plugin whose `edit` saves headers declares `editsHeaders: true` (only with `listKeptBy: "cli"`: Lithe keeps no header values for a provider it saves). Then `addProvider` and `updateProvider` may carry `headers: [{name, value?}]`, the whole list after the change: a header with `value` takes it; one without keeps the value of that name (ASCII case ignored), `agentProviders.unknownHeader` when there is none; a header left out is removed; a change without `headers` keeps them all. At most 64 headers, names unique and none an HTTP client sets itself (such as `Host` or `Content-Length`), values 1–8192 bytes without control characters, else `agentProviders.invalidHeaders`; `headers` without `editsHeaders` is `agentProviders.unsupportedOperation`. Header values are write-only like keys, handed in memory to the plugin's `edit` and `probe` only.
- **Probes** (added within `agents` 0): once the plugin declares a `probe` function and the `probes` it answers (`fetchModels`, `testConnection`), the host may, on the user's click, send `agentProviders.fetchModels` to list the models a provider serves, or `agentProviders.testConnection` to test the endpoint, key and model with the smallest request of the protocol. The plugin's backend makes the request with its own HTTP client; Core does no networking and reads no key. Core checks that the request comes from the user (`agentLibrary.userActionRequired`), that the plugin declares the probe (`agentProviders.unsupportedProbe`), that the fields and endpoint are valid, and that the provider exists (`agentProviders.unknownProvider`, `agentProviders.noEndpoint`); then it gives the plugin the provider with what the agent has filled in, the key and headers the user typed, the time budget `timeoutMilliseconds` (20 seconds) and the answer size limit `maximumResponseBytes` (8 MiB for a list of models, 64 KiB for a connection test), and waits at most 30 seconds. The plugin reaches only the endpoint's origin, follows no redirect, and uses the proxy and certificates the CLI would. The answer has only a closed `category` (`ok`, `unauthorized`, `notFound`, `rateLimited`, `requestRejected`, `serverError`, `redirected`, `invalidResponse`, `responseTooLarge`, `timeout`, `dnsFailed`, `connectFailed`, `tlsFailed`, `noKey`, `unsupported`), the HTTP `status`, the server's error `code`, `durationMs` and the `models`; no field holds text, so no server message reaches the host, which shows its own message for each category. A failed connection is a result, not a refusal; a failed call is `agentProviders.probeFailed` and an answer that breaks the rules `agentProviders.invalidProbeAnswer`. A probe saves nothing, and nothing probes in the background.

The commands are `agentProviders.read {agent?}`, `agentProviders.apply {agent, change}`, `agentProviders.restore {agent, discardLaterChanges?}`, `agentProviders.showModels {agent, show?, hide?}`, `agentProviders.readModelSettings {agent}`, `agentProviders.applyModelSettings {agent, settings}`, `agentProviders.fetchModels {agent, provider, key?, headers?}` and `agentProviders.testConnection {agent, provider, key?, headers?}`; fields, refusal codes and a full example are in the [contract](../../contract/v1/README.md#models-and-providers), the rules of listed models in its [Listed models](../../contract/v1/README.md#listed-models), presets, headers and probes in its [Provider presets](../../contract/v1/README.md#provider-presets), [Request headers](../../contract/v1/README.md#request-headers) and [Probes](../../contract/v1/README.md#probes), and sample data in `fixtures/agents/model-catalog.json` and `fixtures/agents/provider-probes.json`.

### Backups before a change, and restore

Before Core replaces any of an agent's files, it backs the file up under `backups/` in the library directory (directories `0700`, files `0600`), whichever command replaces it: a declared file `agentProviders.apply` changes, a declared file `agentLibrary.apply` changes for an MCP server or hook, and the instruction file an `agentLibrary.apply` write or import or the sync after an `agentLibrary.save` changes, including the write over an edited block that the user confirmed with `replace: true`. A skill link replaces and removes nothing of the agent's own, so it is not backed up, and a restore leaves it as it is. When the backup cannot be kept, the file is not changed and either command refuses with `agentProviders.backupFailed`.

- **One baseline per file**: the baseline is the file as it was before Lithe's first change since the last restore, or that it did not exist. Whether the library or a providers change reaches the file first, it is kept once and later changes never replace it, also when a CLI keeps its MCP servers and model providers in one file. Core also keeps the SHA-256 of what Lithe last wrote and the newest 20 earlier contents. A backup is a byte-for-byte copy and may hold keys; it stays in the local Lithe data directory and never goes into a log, a plugin or the host.
- **Status**: while a backup exists, each agent of `agentLibrary.read`, and of `agentProviders.read` for an agent that declares `providers`, carries the same `backup: {savedAtMs, modifiedSince}`: when the oldest baseline was kept, and whether a backed-up file now differs from what Lithe last wrote (a file that is gone or cannot be read counts as changed).
- **Restore**: `agentProviders.restore {agent, discardLaterChanges?}` accepts only a request the user started, for any agent that declares `configuration` and whose plugin is granted, with or without `providers`. It puts each backed-up file back as its baseline, removing a file that did not exist. No backup is `agentProviders.noBackup`, a file changed after Lithe's last write without `discardLaterChanges: true` is `agentProviders.changedSinceApply` (neither writes anything), and a restore that cannot be written is `agentProviders.restoreFailed`.
- **State follows the disk after a restore**: before it puts the instruction file back, Core forgets the digest of what it last put in the block and turns the agent's `enabled` off, answering `{restored: true, unfollowed}`; `unfollowed` says whether the restore stopped the agent following the library (`false` when no instruction file was put back, the agent did not follow, or `library.json` cannot be read). `instructions.state` then follows what the file holds; once the user turns following on again, the block goes after the restored text, and a block in it Lithe did not write is `edited`. MCP servers and hooks are read from the restored files. The rest of the library, the providers Lithe keeps and the keys a plugin keeps do not change.
- The backups of library changes, `backup` in `agentLibrary.read` and restoring an agent without `providers` were added within `agents` 0. An older Core backs up only what `agentProviders.apply` replaces, gives no `backup` in `agentLibrary.read`, and refuses `agentProviders.restore` for an agent without `providers` with `agentProviders.notDeclared`. See the [contract](../../contract/v1/README.md#backups-and-restore).

### Contract sections

| Section | Content |
| --- | --- |
| [Agents](../../contract/v1/README.md#agents) | Overview and manifest example |
| [Agent declarations](../../contract/v1/README.md#agent-declarations) | Fields, limits, and the programs the install review lists |
| [Agent permissions and activation](../../contract/v1/README.md#agent-permissions-and-activation) | The five permissions, `onAgent:<id>`, and refusal codes |
| [Host commands](../../contract/v1/README.md#host-commands) | The `agents.*` commands the host calls and the event queue |
| [Native sessions](../../contract/v1/README.md#native-sessions) | Launch flow, notifications, host methods, session events |
| [Session records](../../contract/v1/README.md#session-records) | Session sources, the `scan` and `read` functions, totals, and refusal codes |
| [Agent configuration](../../contract/v1/README.md#agent-configuration) | The `configuration` declaration, the library's storage, commands and filters, the `read` and `edit` functions, limits, and refusal codes |
| [Instruction files](../../contract/v1/README.md#instruction-files) | Lithe's block in the instruction file, its states, the sync after a save, import, and how existing data is migrated |
| [Models and providers](../../contract/v1/README.md#models-and-providers) | `configuration.providers`, the `agentProviders.*` commands, snapshots and changes, privacy rules, and refusal codes |
| [Backups and restore](../../contract/v1/README.md#backups-and-restore) | Backups before library and providers changes, the `backup` status, `agentProviders.restore` and its refusal codes |
| [Privacy and logging](../../contract/v1/README.md#privacy-and-logging) | Logs carry only IDs and metadata; no credential file is read |
| [Limits of version 0](../../contract/v1/README.md#limits-of-version-0) | No ACP client; trusted local workspaces only |
| [Rust Core API: Commands](https://github.com/Lithe-IDEA/Lithe-core-rust/blob/main/rust/contracts/rust-core-api.md#commands) | The `agents.*`, `agentSessions.*`, `agentLibrary.*`, and `agentProviders.*` commands (Rust Core API document) |

### Examples and cases

| File | Content |
| --- | --- |
| [`agents/agents.plugin.json`](../../contract/v1/fixtures/agents/agents.plugin.json) | An agent with a native session, a terminal form, an update command, one session source, and a library configuration declaration |
| [`agents/terminal-agent.plugin.json`](../../contract/v1/fixtures/agents/terminal-agent.plugin.json) | A terminal-only agent without a backend |
| [`manifest/invalid-manifests.json`](../../contract/v1/fixtures/manifest/invalid-manifests.json) | Rejection cases built on these two manifests |
| [`agents/native-session.json`](../../contract/v1/fixtures/agents/native-session.json) | Native-session notifications with the calls each session's handler receives, the `turnEnded` reports of failed starts and prompts, and the `agents` host method requests; all four SDKs test against it |
| [`folder-categories-v1.json`](../../../../rust/fixtures/agents/folder-categories-v1.json) | Cases of the `category` of a session directory group: roots, temporary directories and hidden folders in macOS, Linux and Windows path forms |

### 停止竞争和事件恢复

停止中的当前轮次仍可能报告问题。Core 校验问题的结构、限额、能力和轮次，随后抑制它；同一批的结束事件继续生效。插件可以撤回该问题，不能因为用户已停止就反复重报整个结束批次。畸形或其他轮次的事件仍使整批报告失败，四语 SDK 的报告类型和调用接口均不变。

桌面宿主的事件重放同时受 8192 条和 16 MiB 限额约束，每个活动会话只保留最新交互快照。被拒绝的补充通过独立 `recoveries` 返回，宿主恢复后在下次 `agents.waitEvents` 用 `acknowledge` 确认序列；仅推进游标不代表恢复成功。预留恢复容量耗尽时，新的补充会在交付前返回 `agents.interactionBusy`。详情见[原生会话契约](../../contract/v1/README.md#native-sessions)。
