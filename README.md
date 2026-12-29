# Translune 译境

快速唤醒的 Windows 桌面 AI 翻译 / 润色工具。Rust + Tauri 构建，交互逻辑对标 DeepL 桌面版，并在其基础上做了几处改进：流式输出、润色原文对比、自定义风格、浅色主题与历史记录。

## 界面预览

<p>主界面（1120×700）：</p>
<p><img src="docs/screenshots/main.png" width="800" alt="主界面"></p>

<p>唤醒小窗（540×470，约为界面一半大小；连按两次 Ctrl+C 时在光标旁弹出，与主界面同风格）：</p>
<p><img src="docs/screenshots/quick.png" width="386" alt="唤醒小窗"></p>

## 核心功能

- **连按两次 Ctrl+C 唤醒**：在任意软件中选中文字，按两次 Ctrl+C（间隔 0.45 秒内），窗口自动弹出并开始翻译。
- **唤醒小窗**：主界面已打开（可见且未最小化）时，唤醒的文字直接显示在主界面；主界面在托盘里或已最小化时，只在光标旁弹出一个与主界面同风格的小窗（翻译 / 润色、风格、语言、复制、替换原文），不显示主界面。原文区与结果区之间有可拖动的分隔条（双击恢复默认，方向键微调）；小窗右上角可把文本交给主界面继续处理。
- **结果直接替换原文**：点击「替换原文」或按 Ctrl+Enter，窗口自动隐藏，把结果粘贴回原软件中选中的文字。
- **翻译 / 润色双模式**：翻译支持 20 种语言互译；源语言与目标语言默认都是「自动检测」——目标语言为自动时，原文不是系统语言就译为系统语言（读取 Windows 显示语言），原文是系统语言就译为英语。润色保持原语言不变。
- 系统语言本身是英语时，「译为英语」等于不翻译，此时反向目标自动改为简体中文。
- **流式输出**：结果逐字显示，可随时停止或重新生成。
- **单个词语的详细释义**：翻译模式下，输入是单个词语或短语（没有句子标点、长度很短）时，输出词典式释义——首选译名、按词性分组（名词、形容词等）列出的多种含义和例句；「替换原文」只填入首选译名。可在设置 → 通用中关闭。
- **润色对比原文**：润色完成后可切换「对比原文」，以红删绿增的方式查看逐词改动。
- **风格预设**：通用、书信、科研论文、3GPP 提案、商务邮件、技术文档、法律合同、口语社交；可新建 / 编辑 / 删除自定义风格。
- **自带模型 API 配置**：兼容 OpenAI 格式的接口，内置 DeepSeek、OpenAI、Moonshot、智谱、通义千问、Qwen-MT、SiliconFlow、Groq、Ollama 等预设（预置的 Base URL 与模型按各家的最新文档维护），可「测试连接」。
- **Qwen-MT 翻译专用接口**：按其文档要求只发送一条用户消息并附带 `translation_options`（源语言、目标语言的英文全称），`qwen-mt-plus` 的累积式流式输出也已适配；它是翻译专用模型，不支持润色。
- **选择持久化**：风格与翻译 / 润色模式的每次切换都会立即写入配置，下次翻译 / 润色和下次启动都保持不变，直到你再次切换；载入历史记录不会改动当前的模式、风格与语言。
- **自适应显示**：以「每显示器 DPI 感知 v2」运行，界面随系统缩放与跨显示器自动调整；窗口按所在显示器的工作区自动缩小并居中，窄窗口下按钮自动收为图标，屏幕比最小尺寸还小时临时放宽最小尺寸。
- **单实例**：程序已在运行时再次启动（快捷方式、任务栏图标等），不会开第二个进程，而是让已有实例显示主界面。
- **其他**：深色 / 浅色主题、历史记录（最近 100 条）、失焦自动隐藏、窗口置顶、开机自启、系统托盘常驻。

## 快捷键

| 按键 | 作用 |
| --- | --- |
| Ctrl + C + C | 在任意软件中唤醒并翻译选中文字（主界面已打开则显示主界面，否则弹出小窗） |
| Ctrl + Shift + D | 显示 / 聚焦主窗口 |
| Ctrl + Enter | 把结果替换回原软件中的选中文字 |
| Ctrl + Shift + Enter | 立即重新生成 |
| Ctrl + Tab | 切换翻译 / 润色 |
| Ctrl + Shift + C | 复制结果 |
| Ctrl + H | 历史记录 |
| Ctrl + , | 设置 |
| Esc | 隐藏窗口（关闭按钮同样是隐藏到托盘） |

## 使用

1. 启动 `src-tauri/target/release/translune.exe`（或双击运行）。
2. 点击右上角设置，在「模型 API」页选择服务商预设，填入 API Key，点击「测试连接」确认可用后保存。
3. 在任意软件中选中文字，连按两次 Ctrl+C。

API Key 保存在本机 `%APPDATA%\com.mervyn.translune\config.json` 中（明文），仅用于向你配置的服务商发起请求。

## 构建

需要 Rust 工具链、Visual Studio Build Tools（C++ 工作负载）与 WebView2 运行时。

```powershell
cd src-tauri
cargo build --release      # 产物：target/release/translune.exe
cargo test                 # 单元测试
```

前端是纯静态文件（`ui/`），不需要 Node 构建；修改 `ui/` 下的文件后需要重新执行 `cargo build` 才会重新打包进可执行文件。

## 发布包

发布产物见 [GitHub Releases](../../releases)（v0.1.0 起）：

- `Translune_0.1.0_x64-setup.exe`：NSIS 安装程序（为当前用户安装，带桌面与开始菜单快捷方式）。未做数字签名，首次运行可能出现 SmartScreen 提示。
- `Translune-0.1.0-portable-win64.zip`：便携包，解压即用。包内的 `portable.txt` 让设置和历史记录保存在程序同目录的 `data` 文件夹，随程序一起移动；删除它则恢复为系统用户目录。
- `Translune.exe`：免安装的单文件程序，配置保存在系统用户目录。

重新生成安装包：在 `src-tauri` 目录执行 `npx --yes @tauri-apps/cli@2.13.1 build`（需要 Node.js，Tauri CLI 会自动下载 NSIS）。

## 目录结构

```
ui/                 前端界面（index.html 主界面 / quick.html 唤醒小窗 / styles.css / app.js）
src-tauri/
  src/main.rs       应用入口、状态与窗口生命周期
  src/hotkey.rs     低层键盘钩子：Ctrl+C+C 与 Ctrl+Shift+D
  src/inject.rs     剪贴板、按键注入、窗口前台切换、Win11 圆角
  src/llm.rs        OpenAI 兼容接口的流式调用与提示词拼装
  src/styles.rs     内置风格与提示词
  src/config.rs     配置与历史记录持久化
  src/commands.rs   Tauri 命令（任务、替换、设置等）
  src/tray.rs       系统托盘
tools/mock-llm.mjs  本地模拟模型服务（无 API Key 时用于联调）
tools/preview-server.mjs  在浏览器中预览 ui/（无需 Tauri 运行时，app.js 会退化为预览桩）
tools/check-windows.ps1  启动程序并列出其窗口（确认主界面与小窗的创建与可见状态）
tools/make-icons.ps1, tools/pack-ico.mjs  图标生成脚本
```

## 本地联调（无 API Key）

```powershell
node tools/mock-llm.mjs 18787
```

然后在设置中把 Base URL 改为 `http://127.0.0.1:18787/v1`、模型名任意、API Key 任意，即可验证流式翻译 / 润色的完整链路。

## 已知限制

- 替换原文依赖原软件支持 Ctrl+V 粘贴；终端类程序可能无法粘贴，此时结果会复制到剪贴板。
- 在终端里连按两次 Ctrl+C 会发送两次中断信号，请改用 Ctrl+Shift+D 唤出窗口后手动粘贴。
- 提示词与风格规则由模型执行，输出质量取决于所配置的模型。

## 许可证

[MIT](LICENSE) © 2026 Guangyu Jiang
