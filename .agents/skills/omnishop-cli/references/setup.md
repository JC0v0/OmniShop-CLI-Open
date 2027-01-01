# 安装、验收和账号绑定

## 复用或安装

1. 先定位已有安装。核对 `git remote get-url origin` 指向 `JC0v0/OmniShop-CLI-Open`，检查 `git status --short`。已能运行就跳过构建。不要为查店重装、覆盖本地修改或迁移 `data/`。有多个安装目录时，先确认用户用哪一个，账号库跟随可执行文件。
2. 首次安装需要 Git、Rust 稳定版（含 Cargo）、Node.js 24+ 和 npm。用 `git --version`、`rustc --version`、`cargo --version`、`node --version`、`npm --version` 检查。按当前系统补齐缺项，遇到必须由用户操作的系统授权就说明具体步骤。
3. 没有本地项目时，在用户指定的父目录或主目录执行下列命令。目标已存在时先核对内容，不要覆盖。

```sh
git clone https://github.com/JC0v0/OmniShop-CLI-Open.git
cd OmniShop-CLI-Open
```

4. 从项目根目录只运行当前系统对应的一条安装命令。

| 环境 | 额外依赖 | 命令 |
| --- | --- | --- |
| Windows x64 | PowerShell 7、Rustup | `pwsh -File .\scripts\dev.ps1 -Setup` |
| macOS Intel / Apple 芯片 | Xcode Command Line Tools、Bash、curl、shasum | `bash scripts/dev.sh --setup` |
| Linux x64 / ARM64 | glibc、Bash、curl、sha256sum、C 编译器、pkg-config、OpenSSL 开发包 | `bash scripts/dev.sh --setup` |

脚本联网安装依赖和 Chromium，下载并校验 SQLCipher。校验失败时停止，按项目 `native/README.md` 排查。保留根目录的 `packages/`、`node_modules/`、`native/`，不要单独搬走可执行文件。旧版本升级先读项目 `README.md` 的「旧版升级」。

## 让 Agent 找到 Skill

从项目中的 `.agents/skills/omnishop-cli/` 读取 `SKILL.md`。已支持该项目目录的助手直接使用。需要跨项目使用时，按当前助手支持的安装方式导入整个 `omnishop-cli` 目录，保留 `references/` 和 `agents/`，避免嵌套同名目录或覆盖用户修改。只复制 Skill 不会安装 CLI。

检查安装位置的 `SKILL.md` 和 `references/setup.md` 都能打开，再检查助手的技能列表能否找到 `omnishop-cli`。如果需要重启或新会话才能加载，告知用户，本轮直接阅读文件继续。宿主不支持安装时说明限制，区分「本轮可读取」和「已安装」。

## 验收

在项目根目录执行以下命令，Windows 用 `.\omnishop.exe` 替换 `./omnishop`。

```bash
./omnishop --help
./omnishop douyin list
./omnishop account list
```

帮助能打开、查询清单返回 `status=ok` 且 `data.sections` 非空，说明程序和目录可读。`account list` 的 `data.localOnly=true` 表示只读本地，`data.accounts=[]` 表示当前安装尚无绑定。记录 CLI 目录、Skill 加载状态和绑定情况。仅完成本地验收时不能声称已成功访问平台。

## 本人登录和验证

- 未绑定时，让用户在项目根目录的交互终端运行 `./omnishop account add`，或指定 `--platform` 和登录平台名。用户本人在本机输入账号、密码，按官网提示完成扫码、短信、选店或选择企业。登录需要图形桌面，抖店和罗盘用 Chromium，拼多多、快手和旺店通用 Google Chrome。
- 已有绑定时，让用户在本机运行 `./omnishop account manage`。`session_ttl_expired` 或 `login_required` 先复验，必要时重登。`verification_required` 由用户本人完成验证。恢复后用对应平台的 `account status` 核对原绑定，再继续原请求。
- Windows 默认使用当前用户保护密钥。macOS 和 Linux 首次建库需本人设置独立口令。遇到 `vault_locked` 时提示用户按 CLI 指引在本机控制台解锁。不得收集、代输或记录口令、验证码及会话内容，不得读取或复制账号库来绕过登录。
- 罗盘需单独授权。只有用户明确同意使用该抖店档案的邮箱密码登录并接受罗盘协议后，才引导本人执行 `./omnishop auth compass-login --binding "完整绑定编号" --confirm`。未同意时跳过罗盘，说明受影响的指标。
