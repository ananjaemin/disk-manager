<div align="center">

<img src="docs/images/icon.png" width="128" height="128" alt="">

# Disk Manager

**找出占满开发用 Mac 的东西，说明它为什么在那里，只有你同意才会删除。**

<a href="README.md">English</a> · <a href="README.ko.md">한국어</a> · <b>简体中文</b> · <a href="README.ja.md">日本語</a>

[![License: MIT](https://img.shields.io/badge/license-MIT-0b63ce?style=flat-square)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-0a7890?style=flat-square&logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/engine-Rust-5a54d0?style=flat-square&logo=rust&logoColor=white)
![Swift](https://img.shields.io/badge/app-Swift-b45c06?style=flat-square&logo=swift&logoColor=white)

</div>

https://github.com/user-attachments/assets/ee785fc4-6687-4b1f-a9b2-e8a96e280259

清理工具知道哪些文件夹是缓存，却不知道某个 worktree 里还有未推送的提交，不知道某个脚本依赖着旧的模拟器，也不知道删除一个13 GB 的文件夹其实只能腾出 3 GB，因为其余部分是与别处共享的。

Disk Manager 会在建议删除**之前**先检查这些。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.en.webp">
  <img src="docs/images/hero-light.en.webp" alt="Disk Manager 的窗口和菜单栏面板" width="1000">
</picture>

## 特点

- **为开发者打造。** 检查 Git worktree、Xcode 与 Gradle 构建产物、iOS 与 Android 模拟器、各种包缓存以及 AI 模型。
- **逐项说明。** 它是什么、谁在使用、上次使用时间、删除后会失去什么、如何恢复。
- **谨慎。** 每次删除前都会重新检查，先备份未保存的工作，并留下记录。
- **大小真实。** 只计算删除后确定能腾出的空间，不包括与其他文件夹共享的部分。
- **轻量。** 菜单栏程序约占 15 MB 内存，空闲时几乎不使用 CPU。
- **管理所有 Mac。** 通过 SSH 查看和清理其他 Mac，不需要账号，也不需要服务器。
- **可选的 AI 意见。** 用一句话说明某个项目的用途，但从不做决定。

## 安装

需要 macOS 14 或更高版本，支持 Apple 芯片和 Intel Mac。

1. 从[最新版本](https://github.com/ananjaemin/disk-manager/releases/latest)下载 **DMG**。
2. 打开后，把 **Disk Manager** 拖到“应用程序”文件夹。
3. 打开应用。macOS 会提示无法验证它的开发者，请关闭该提示。
4. 前往**系统设置 > 隐私与安全性**，向下滚动并点按**仍要打开**，然后点按**打开**。

之所以需要第 3 步和第 4 步，是因为本应用没有使用付费的 Apple 开发者账号签名。Apple 的说明见[这里](https://support.apple.com/en-us/102445)。如果不想这样做，也可以[自行构建](#自行构建)。

> [!IMPORTANT]
> 随后 macOS 会询问是否允许应用读取“文稿”等文件夹，更新之后也可能再次询问。请立即作出选择：在此之前，其他程序也可能一直等待而无法读取这些文件夹。

第一次检查会读取所有文件夹，需要几分钟。之后只需几秒。如果希望重启后菜单栏程序仍然出现，请在应用设置中打开 **Open at login**。更新时，下载新的 DMG 并替换应用即可。

### 自行构建

需要 [Xcode](https://developer.apple.com/xcode/) 和 [Rust](https://rustup.rs)，可以省去第 3 步和第 4 步：

```sh
git clone https://github.com/ananjaemin/disk-manager.git
cd disk-manager
app/install.sh
```

应用会安装到 `/Applications`，菜单栏程序会在登录时自动启动。如果不需要自动启动，请加上 `--no-login`。再次运行即可更新。

## 检查哪些内容

| | 满足以下条件时标为“可以安全删除” |
|---|---|
| **Git worktree** | 没有改动、已合并、闲置一段时间，并且没有被任何程序、容器或编程智能体使用 |
| **缓存与构建产物**：Xcode、Gradle、npm、pnpm、Yarn、Bun、uv、pip、Go、Cargo、CocoaPods、SwiftPM、Homebrew、Playwright、Cypress | 没有程序正在使用，并且最近一天内没有用过 |
| **iOS 与 Android 模拟器** | 30 天未使用，并且你的脚本中没有提到它 |
| **模拟器运行时** | 没有正在运行或使用它的模拟器 |
| **Hugging Face 模型** | 从不自动标记，始终由你确认 |

其余项目会附上理由，由你查看后决定；正在使用的则不会触碰。主仓库、Docker 数据和个人文件夹永远不会被建议删除。

## 未经同意，绝不删除

<table>
<tr>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/confirm-discard-dark.en.webp"><img src="docs/images/confirm-discard-light.en.webp" alt="删除前的确认窗口，列出未保存的文件" width="380"></picture></td>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/opinion-dark.en.webp"><img src="docs/images/opinion-light.en.webp" alt="带有 AI 意见的项目详情" width="380"></picture></td>
</tr>
<tr>
<td valign="top"><b>最后确认</b><br>准确列出要删除的内容和代价。未保存的工作会先备份。</td>
<td valign="top"><b>事实在前，意见分开</b><br>判断只依据已核实的事实。AI 的看法会标明是意见，不会改变任何判断。</td>
</tr>
</table>

- 删除前会逐项重新检查。如果正在使用或已发生变化，就保持原样。
- 如果某项用来保护你工作的检查无法进行，就不会删除。
- 删除 worktree 之前，未保存的文件会备份到 `~/.local/state/disk-manager/backups`，并验证备份可以读取。
- 分支会保留。不在任何分支上的提交会保存在 `refs/disk-manager/` 下。
- 会找出并显示藏在构建文件夹中的签名密钥和 git 仓库。
- 含有子模块、内部有其他 worktree，或内部挂载了磁盘的 worktree 永远不会被删除。
- 记录会说明删除了什么、何时删除以及如何恢复。

删除的内容不会进入废纸篓。macOS 只显示当前用户打开的文件，因此以 root 身份运行的程序只有在命令行中包含该文件夹时才会被发现。

## 对 Mac 很轻

在 M1 Max 上测得，共 71 个文件夹、63 个项目：

| | 耗时 | CPU 时间 | 内存 |
|---|---|---|---|
| 日常检查 | 约 4 秒 | 2 至 3 秒 | 10 MB |
| 菜单栏程序，空闲时 | – | 每分钟不到 0.01 秒 | 14 MB |
| 窗口，打开时 | – | 每分钟 0.01 秒 | 约 45 MB |

引擎只在需要时运行，完成后立即退出。它会向 macOS 询问哪些内容发生了变化，只读取这些部分。关闭窗口后内存会全部释放。向 GitHub查询拉取请求时会启动 `gh`，它会短暂占用约 60 MB 内存。

## 连接其他 Mac

把应用内的引擎复制到另一台 Mac 一次，更新后需要重新复制：

```sh
scp "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" mini.local:.local/bin/
```

然后在[设置](#设置)的 `hosts` 中添加它，它就会出现在侧边栏和菜单栏中。所有连接都使用你自己的 SSH 密钥，删除前的检查由每台 Mac自行完成。

## AI 意见

连接 AI 之前，此功能是关闭的。打开应用的 **Settings > AI opinions > Connect…**，选择 Anthropic、OpenAI、Ollama 或其他服务器，粘贴密钥并选择模型。应用会先试用一次，成功后才保存。Ollama 在你的 Mac 上运行，不需要密钥；只有名称中带有 “cloud” 的模型会向外发送数据。

- **会发送：** 名称、路径、提交、拉取请求和智能体会话的标题、未保存文件的名称，以及判断理由。**绝不**发送文件内容。
- AI 意见不会改变判断、不会勾选任何项目，也不会删除任何内容。
- 回答会保留两周，因此只会询问新增或有变化的项目。费用由你自己的账户承担。
- **密钥**保存在 macOS 钥匙串中，只会发送给你输入时所选的服务器。以你的身份运行的程序可以读取它，这与放在文件中的密钥相同，但它在磁盘上是加密的。
- 其他服务器需要使用 OpenAI 格式（地址以 `/chat/completions` 结尾）或 Anthropic 格式（`/messages`）。如果不使用应用，可以自己在[设置](#设置)中填写 `ai`，此时 `keyFile` 指向只包含密钥的文件。

除此之外，只有通过你自己的 `gh` 查询拉取请求时才会联网，其他内容都不会离开你的 Mac。

## 终端与编程智能体

命令行程序就在应用内。把它链接到 `PATH` 中的文件夹：

```sh
ln -s "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" ~/.local/bin/

disk-manager scan                    # 检查并说明，不删除任何内容
disk-manager show worktree-1a2b3c    # 某个项目的全部信息
disk-manager clean <plan> <id>...    # 重新检查、询问、删除
disk-manager log <text>              # 删除了什么，以及如何恢复
```

供程序使用时加上 `--json`，在其他 Mac 上运行时加上 `--host mini`。如果想让编程智能体来说明，请让它阅读
[`skills/disk-manager/SKILL.md`](skills/disk-manager/SKILL.md)。命令行按 1024³ 字节计算，应用则与系统设置一样按 1000³ 字节计算。

## 设置

位于 `~/.config/disk-manager/config.json`，所有选项都是可选的：

```json
{
  "repoRoots": ["~/Developer"],
  "referenceRoots": ["~/scripts"],
  "protect": ["~/Developer/keep-this"],
  "idleDays": { "worktree": 3, "device": 30, "runtime": 60 },
  "hosts": { "mini": { "ssh": "mini.local", "command": "~/.local/bin/disk-manager" } },
  "ai": {
    "url": "https://api.example.com/v1/chat/completions",
    "model": "some-model",
    "keyFile": "~/.config/disk-manager/ai-key"
  }
}
```

| | |
|---|---|
| `repoRoots` | 在哪些文件夹中查找 git 仓库 |
| `referenceRoots` | 存放脚本的文件夹。其中提到的模拟器或模型不会被视为闲置 |
| `protect` | 该文件夹及其内容永远不会被建议删除 |
| `idleDays` | 需要闲置多少天 |

## 主题

共六种，各有浅色和深色。应用界面目前支持英文和韩文。

<img src="docs/images/themes.webp" alt="六种主题" width="1000">

## 卸载

在应用设置中关闭“Open at login”，退出菜单栏程序，然后把应用移到废纸篓。设置位于 `~/.config/disk-manager`，记录和备份位于`~/.local/state/disk-manager`。

## 开发

```sh
cd engine && cargo test && cargo clippy --all-targets
cd app && swift test        # 需要先用 --release 构建引擎
app/pictures.sh             # 生成本页的图片
app/release.sh              # 生成 DMG
```

`engine/` 是负责查找、检查和删除的 Rust 程序。`app/` 包含窗口（SwiftUI）和菜单栏程序（AppKit）。保证安全删除的规则写在
[`AGENTS.md`](AGENTS.md) 中。欢迎提交问题和拉取请求。

## 许可证

[MIT](LICENSE)。应用所含程序库的许可证可以在应用设置中查看。
