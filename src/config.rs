use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::platform::AppPaths;

/// 默认配置只提供一个内置 `DIRECT` 节点，确保首次启动无需订阅即可运行。
const DEFAULT_MIHOMO_CONFIG: &str = include_str!("../config/mihomo/default.yaml");

fn default_mihomo_version() -> String {
    // 版本由构建脚本从随包内核 manifest 注入，避免在运行时代码中重复维护。
    env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION").to_owned()
}

/// 应用支持的界面语言；JSON 使用稳定的 BCP-47 风格标识保存。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Language {
    /// 简体中文，也是首次启动时的默认语言。
    #[default]
    #[serde(rename = "zh-CN")]
    Chinese,
    /// 美式英文。
    #[serde(rename = "en-US")]
    English,
}

impl Language {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Chinese => "zh-CN",
            Self::English => "en-US",
        }
    }

    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Chinese => Self::English,
            Self::English => Self::Chinese,
        }
    }
}

/// 应用支持的界面主题，JSON 中使用小写字符串保存。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Theme {
    /// 深色主题。
    Dark,
    /// 浅色主题，也是首次启动时的默认值。
    #[default]
    Light,
}

impl Theme {
    pub(crate) fn is_dark(self) -> bool {
        self == Self::Dark
    }

    pub(crate) fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// TUN 虚拟网卡使用的协议栈；JSON 与 Mihomo YAML 均以小写名称保存，默认使用 `mips`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TunStack {
    /// Mihomo 自研 IP 协议栈，v1.19.32 起为上游内核默认值。
    #[default]
    Mips,
    /// 系统协议栈处理 TCP、gVisor 处理 UDP。
    Mixed,
    /// 使用操作系统原生协议栈。
    System,
    /// 使用用户态 gVisor 协议栈。
    Gvisor,
}

impl TunStack {
    pub(crate) fn all() -> [Self; 4] {
        [Self::Mips, Self::Mixed, Self::System, Self::Gvisor]
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Mips => "mips",
            Self::Mixed => "mixed",
            Self::System => "system",
            Self::Gvisor => "gvisor",
        }
    }

    /// 忽略大小写解析 Mihomo 配置中的 `tun.stack`；未知值返回 None。
    pub(crate) fn from_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mips" => Some(Self::Mips),
            "mixed" => Some(Self::Mixed),
            "system" => Some(Self::System),
            "gvisor" => Some(Self::Gvisor),
            _ => None,
        }
    }
}

/// 入站监听协议类型；与 Mihomo `mixed-port` / `port` / `socks-port` 一一对应。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum InboundProtocol {
    /// 同时接受 HTTP 与 SOCKS5（默认）。
    #[default]
    Mixed,
    /// 仅 HTTP / HTTPS 代理。
    Http,
    /// 仅 SOCKS5 代理。
    Socks,
}

impl InboundProtocol {
    pub(crate) fn all() -> [Self; 3] {
        [Self::Mixed, Self::Http, Self::Socks]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mixed => "Mixed",
            Self::Http => "HTTP",
            Self::Socks => "SOCKS",
        }
    }
}

/// 客户端默认入站监听配置；默认绑定 `127.0.0.1:7890`（仅本地、Mixed 协议）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct InboundConfig {
    /// 监听端口（1024~65535，默认 7890）。
    pub(crate) port: u16,
    /// 监听协议（Mixed / HTTP / SOCKS）。
    pub(crate) protocol: InboundProtocol,
    /// 是否允许局域网接入；false 绑定 `127.0.0.1`，true 绑定 `*` / `0.0.0.0`。
    pub(crate) allow_lan: bool,
}

impl Default for InboundConfig {
    fn default() -> Self {
        Self {
            port: 7890,
            protocol: InboundProtocol::Mixed,
            allow_lan: false,
        }
    }
}

impl InboundConfig {
    /// 界面展示及绑定说明地址：`0.0.0.0`（局域网）或 `127.0.0.1`（仅本地）。
    pub(crate) fn listen_addr(&self) -> &'static str {
        if self.allow_lan {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        }
    }

    /// 写入 Mihomo `bind-address`：`*` 允许全网卡接入，`127.0.0.1` 仅限本机回环。
    pub(crate) fn bind_address(&self) -> &'static str {
        if self.allow_lan { "*" } else { "127.0.0.1" }
    }

    /// 本机客户端（订阅下载、更新检查等）连接内核入站使用的代理 URL。
    pub(crate) fn local_proxy_url(&self) -> String {
        match self.protocol {
            InboundProtocol::Mixed | InboundProtocol::Http => {
                format!("http://127.0.0.1:{}", self.port)
            }
            InboundProtocol::Socks => format!("socks5://127.0.0.1:{}", self.port),
        }
    }
}

/// 复制终端代理环境变量命令支持的目标 Shell（对齐 Clash Verge Rev）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProxyEnvShell {
    PowerShell,
    Cmd,
    Bash,
    Fish,
    Nushell,
}

impl Default for ProxyEnvShell {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::PowerShell
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self::Bash
        }
    }
}

impl ProxyEnvShell {
    pub(crate) fn all() -> [Self; 5] {
        [
            Self::PowerShell,
            Self::Cmd,
            Self::Bash,
            Self::Fish,
            Self::Nushell,
        ]
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell",
            Self::Cmd => "CMD",
            Self::Bash => "Bash",
            Self::Fish => "Fish",
            Self::Nushell => "Nushell",
        }
    }
}

/// 计算当前终端代理命令应使用的主机地址：仅本地固定为 `127.0.0.1`，
/// 局域网模式下使用用户保存的网卡 IP，未配置时回退到 `127.0.0.1`。
pub(crate) fn effective_proxy_env_host(allow_lan: bool, saved_lan_ip: Option<&str>) -> &str {
    if !allow_lan {
        return "127.0.0.1";
    }
    saved_lan_ip
        .map(str::trim)
        .filter(|ip| !ip.is_empty())
        .unwrap_or("127.0.0.1")
}

/// 生成可直接粘贴到对应终端的代理环境变量命令（对齐 Clash Verge Rev 各 Shell 语法）。
pub(crate) fn format_proxy_env_command(
    shell: ProxyEnvShell,
    host: &str,
    port: u16,
    protocol: InboundProtocol,
) -> String {
    let authority_host = if host.contains(':') && !host.starts_with('[') {
        std::borrow::Cow::Owned(format!("[{host}]"))
    } else {
        std::borrow::Cow::Borrowed(host)
    };
    let http_proxy = format!("http://{authority_host}:{port}");
    let socks5_proxy = format!("socks5://{authority_host}:{port}");

    match protocol {
        InboundProtocol::Mixed => match shell {
            ProxyEnvShell::Bash => format!(
                "export https_proxy={http_proxy} http_proxy={http_proxy} all_proxy={socks5_proxy}"
            ),
            ProxyEnvShell::Cmd => {
                format!("set http_proxy={http_proxy}\r\nset https_proxy={http_proxy}")
            }
            ProxyEnvShell::PowerShell => {
                format!("$env:HTTP_PROXY=\"{http_proxy}\"; $env:HTTPS_PROXY=\"{http_proxy}\"")
            }
            ProxyEnvShell::Nushell => format!(
                "load-env {{ http_proxy: \"{http_proxy}\", https_proxy: \"{http_proxy}\" }}"
            ),
            ProxyEnvShell::Fish => {
                format!("set -x http_proxy {http_proxy}; set -x https_proxy {http_proxy}")
            }
        },
        InboundProtocol::Http => match shell {
            ProxyEnvShell::Bash => {
                format!("export https_proxy={http_proxy} http_proxy={http_proxy}")
            }
            ProxyEnvShell::Cmd => {
                format!("set http_proxy={http_proxy}\r\nset https_proxy={http_proxy}")
            }
            ProxyEnvShell::PowerShell => {
                format!("$env:HTTP_PROXY=\"{http_proxy}\"; $env:HTTPS_PROXY=\"{http_proxy}\"")
            }
            ProxyEnvShell::Nushell => format!(
                "load-env {{ http_proxy: \"{http_proxy}\", https_proxy: \"{http_proxy}\" }}"
            ),
            ProxyEnvShell::Fish => {
                format!("set -x http_proxy {http_proxy}; set -x https_proxy {http_proxy}")
            }
        },
        InboundProtocol::Socks => match shell {
            ProxyEnvShell::Bash => format!(
                "export https_proxy={socks5_proxy} http_proxy={socks5_proxy} all_proxy={socks5_proxy}"
            ),
            ProxyEnvShell::Cmd => format!(
                "set http_proxy={socks5_proxy}\r\nset https_proxy={socks5_proxy}\r\nset all_proxy={socks5_proxy}"
            ),
            ProxyEnvShell::PowerShell => format!(
                "$env:HTTP_PROXY=\"{socks5_proxy}\"; $env:HTTPS_PROXY=\"{socks5_proxy}\"; $env:ALL_PROXY=\"{socks5_proxy}\""
            ),
            ProxyEnvShell::Nushell => format!(
                "load-env {{ http_proxy: \"{socks5_proxy}\", https_proxy: \"{socks5_proxy}\", all_proxy: \"{socks5_proxy}\" }}"
            ),
            ProxyEnvShell::Fish => format!(
                "set -x http_proxy {socks5_proxy}; set -x https_proxy {socks5_proxy}; set -x all_proxy {socks5_proxy}"
            ),
        },
    }
}

/// 活动连接页表格列标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectionColumn {
    Process,
    Target,
    Chain,
    Rule,
    DownloadSpeed,
    UploadSpeed,
    Download,
    Upload,
}

impl ConnectionColumn {
    /// 表格及列显示菜单中的固定展示顺序。
    pub(crate) const ALL: [Self; 8] = [
        Self::Process,
        Self::Target,
        Self::Chain,
        Self::Rule,
        Self::DownloadSpeed,
        Self::UploadSpeed,
        Self::Download,
        Self::Upload,
    ];
}

/// 活动连接页各列的可见性配置；默认全部显示并持久化到 `config/app.json`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ConnectionColumns {
    pub(crate) process: bool,
    pub(crate) target: bool,
    pub(crate) chain: bool,
    pub(crate) rule: bool,
    pub(crate) download_speed: bool,
    pub(crate) upload_speed: bool,
    pub(crate) download: bool,
    pub(crate) upload: bool,
}

impl Default for ConnectionColumns {
    fn default() -> Self {
        Self {
            process: true,
            target: true,
            chain: true,
            rule: true,
            download_speed: true,
            upload_speed: true,
            download: true,
            upload: true,
        }
    }
}

impl ConnectionColumns {
    /// 概览页“最近连接”紧凑预览沿用原有的 6 列布局（不含实时速率列）。
    pub(crate) const fn overview_compact() -> Self {
        Self {
            process: true,
            target: true,
            chain: true,
            rule: true,
            download_speed: false,
            upload_speed: false,
            download: true,
            upload: true,
        }
    }

    pub(crate) const fn is_visible(self, column: ConnectionColumn) -> bool {
        match column {
            ConnectionColumn::Process => self.process,
            ConnectionColumn::Target => self.target,
            ConnectionColumn::Chain => self.chain,
            ConnectionColumn::Rule => self.rule,
            ConnectionColumn::DownloadSpeed => self.download_speed,
            ConnectionColumn::UploadSpeed => self.upload_speed,
            ConnectionColumn::Download => self.download,
            ConnectionColumn::Upload => self.upload,
        }
    }

    pub(crate) fn visible_count(self) -> usize {
        ConnectionColumn::ALL
            .into_iter()
            .filter(|&col| self.is_visible(col))
            .count()
    }

    pub(crate) fn is_all_visible(self) -> bool {
        self.visible_count() == ConnectionColumn::ALL.len()
    }

    /// 切换指定列显示状态；至少保留一列可见，避免整表空白。
    pub(crate) fn toggle(&mut self, column: ConnectionColumn) -> bool {
        if self.is_visible(column) && self.visible_count() <= 1 {
            return false;
        }
        let slot = match column {
            ConnectionColumn::Process => &mut self.process,
            ConnectionColumn::Target => &mut self.target,
            ConnectionColumn::Chain => &mut self.chain,
            ConnectionColumn::Rule => &mut self.rule,
            ConnectionColumn::DownloadSpeed => &mut self.download_speed,
            ConnectionColumn::UploadSpeed => &mut self.upload_speed,
            ConnectionColumn::Download => &mut self.download,
            ConnectionColumn::Upload => &mut self.upload,
        };
        *slot = !*slot;
        true
    }

    /// 防止外部手工改坏配置把所有列都隐藏，至少兜底保留目标列。
    pub(crate) fn ensure_any_visible(&mut self) {
        if self.visible_count() == 0 {
            self.target = true;
        }
    }
}

/// 订阅/导入配置的元数据；YAML 内容按 id 存放在 config/profiles/ 目录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProfileMeta {
    /// 随机生成的安全文件名；不使用用户输入，避免路径穿越。
    pub(crate) id: String,
    /// 界面显示名称。
    pub(crate) name: String,
    /// 订阅地址；本地导入的配置为 None。
    pub(crate) url: Option<String>,
    /// 添加时间（UNIX 秒）。
    pub(crate) added_at: u64,
    /// 最近一次内容更新时间（UNIX 秒）。
    pub(crate) updated_at: u64,
    /// 自动更新间隔（分钟）；0 表示不自动更新（默认，兼容旧配置）。
    #[serde(default)]
    pub(crate) update_interval_minutes: u64,
    /// 最近一次自动更新尝试（UNIX 秒，无论成败）；失败也记录以顺延到期，
    /// 避免失败订阅每分钟到期被反复重试。
    #[serde(default)]
    pub(crate) last_auto_attempt_at: u64,
}

/// Pure Clash 主配置；新增字段必须提供默认值以兼容旧版配置文件。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AppConfig {
    /// 启动时使用的 Mihomo 内核版本，默认取随包内核 manifest 的版本。
    #[serde(default = "default_mihomo_version")]
    pub(crate) mihomo_version: String,
    /// 上次启动版本所携带的内核版本，用于区分“跟随随包版本”和未来的手动选择。
    /// 旧配置缺少该字段时为 None，首次读取后会补写当前随包版本。
    #[serde(default)]
    pub(crate) bundled_mihomo_version: Option<String>,
    /// 界面主题，可选值为 `dark` 或 `light`，默认为 `dark`。
    pub(crate) theme: Theme,
    /// 界面语言，可选值为 `zh-CN` 或 `en-US`，默认为 `zh-CN`。
    pub(crate) language: Language,
    /// 强制为每条连接匹配发起进程（注入 `find-process-mode: always`）；
    /// 关闭时不注入，使用内核默认行为。开关以此文件为唯一事实来源。
    pub(crate) find_process_always: bool,
    /// TUN 虚拟网卡协议栈；以此文件为唯一事实来源，默认 `mips`，开启 TUN 时写入运行时配置。
    pub(crate) tun_stack: TunStack,
    /// 是否在启动与内核就绪后自动开启系统代理；随用户在界面手动开启/关闭而持久化。
    #[serde(default)]
    pub(crate) system_proxy: bool,
    /// 入站代理监听配置（端口、协议与仅本地/局域网范围）。
    #[serde(default)]
    pub(crate) inbound: InboundConfig,
    /// 复制终端代理命令默认选中的 Shell 类型。
    #[serde(default)]
    pub(crate) proxy_env_shell: ProxyEnvShell,
    /// 局域网模式下复制终端代理命令时用户选择的网卡 IP；`None` 表示使用 `127.0.0.1`。
    #[serde(default)]
    pub(crate) proxy_env_lan_ip: Option<String>,
    /// 活动连接页表格各列的显示状态；默认全部显示。
    #[serde(default)]
    pub(crate) connection_columns: ConnectionColumns,
    /// 订阅与导入的配置列表，按用户拖动后的展示顺序保存；新配置追加到末尾。
    pub(crate) profiles: Vec<ProfileMeta>,
    /// 当前激活的配置 id；None 表示使用内置默认配置。
    pub(crate) active_profile: Option<String>,
    /// 手动节点选择：键为完整分组名，值为完整节点名（包括 GLOBAL）；默认空映射。
    /// 跨重启及订阅更新复用同名分组，节点消失时临时使用该组第一项。
    pub(crate) selected_nodes: std::collections::BTreeMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mihomo_version: default_mihomo_version(),
            bundled_mihomo_version: Some(default_mihomo_version()),
            theme: Theme::default(),
            language: Language::default(),
            find_process_always: false,
            tun_stack: TunStack::default(),
            system_proxy: false,
            inbound: InboundConfig::default(),
            proxy_env_shell: ProxyEnvShell::default(),
            proxy_env_lan_ip: None,
            connection_columns: ConnectionColumns::default(),
            profiles: Vec::new(),
            active_profile: None,
            selected_nodes: Default::default(),
        }
    }
}

impl AppConfig {
    /// 将当前配置立即写回 `config/app.json`。
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        let mut json = serde_json::to_string_pretty(self).context("无法序列化应用配置")?;
        json.push('\n');
        crate::platform::file::atomic_write(path, json.as_bytes())
            .with_context(|| format!("无法写入应用配置：{}", path.display()))
    }
}

/// 启动时完成目录初始化后交给应用实体维护的配置状态。
pub(crate) struct LoadedConfig {
    /// 从磁盘读取或按默认值创建的主配置对象。
    pub(crate) config: AppConfig,
    /// 当前平台的程序、配置、数据和内核目录集合。
    pub(crate) paths: AppPaths,
    /// 启动时完成离线安装并校验后的 Geo 数据版本信息。
    pub(crate) geodata_info: crate::mihomo::geodata::GeodataInfo,
}

/// 按当前平台目录策略初始化配置、数据目录和主配置文件。
pub(crate) fn load_or_create() -> Result<LoadedConfig> {
    load_or_create_with_paths(AppPaths::from_current_exe()?)
}

#[cfg(test)]
fn load_or_create_in(app_dir: &Path) -> Result<LoadedConfig> {
    load_or_create_with_paths(AppPaths::portable(app_dir))
}

fn load_or_create_with_paths(paths: AppPaths) -> Result<LoadedConfig> {
    let config_path = &paths.config_file;

    fs::create_dir_all(&paths.config_dir)
        .with_context(|| format!("无法创建配置目录：{}", paths.config_dir.display()))?;
    fs::create_dir_all(&paths.data_dir)
        .with_context(|| format!("无法创建数据目录：{}", paths.data_dir.display()))?;
    fs::create_dir_all(&paths.mihomo_config_dir).with_context(|| {
        format!(
            "无法创建 Mihomo 配置目录：{}",
            paths.mihomo_config_dir.display()
        )
    })?;
    fs::create_dir_all(&paths.mihomo_data_dir).with_context(|| {
        format!(
            "无法创建 Mihomo 数据目录：{}",
            paths.mihomo_data_dir.display()
        )
    })?;
    fs::create_dir_all(&paths.profiles_dir)
        .with_context(|| format!("无法创建配置订阅目录：{}", paths.profiles_dir.display()))?;

    // Geo 规则库随安装包分发，首次启动只从本地只读资源复制到 Mihomo 数据目录。
    // 初始化失败时直接中止，避免后续订阅校验退化为依赖用户网络的隐式下载。
    let geodata_info =
        crate::mihomo::geodata::ensure_bundled(&paths).context("无法初始化随包 Geo 数据")?;

    if !paths.default_mihomo_config_file.exists() {
        // 默认文件只在缺失时生成，后续启动不得覆盖用户已经编辑的 YAML。
        crate::platform::file::atomic_write(
            &paths.default_mihomo_config_file,
            DEFAULT_MIHOMO_CONFIG.as_bytes(),
        )
        .with_context(|| {
            format!(
                "无法创建默认 Mihomo 配置：{}",
                paths.default_mihomo_config_file.display()
            )
        })?;
    }

    let mut config = if config_path.exists() {
        let content = fs::read_to_string(config_path)
            .with_context(|| format!("无法读取应用配置：{}", config_path.display()))?;
        serde_json::from_str(&content)
            .with_context(|| format!("应用配置格式无效：{}", config_path.display()))?
    } else {
        let config = AppConfig::default();
        config.save(config_path)?;
        config
    };

    // 随包内核升级时，仍跟随旧随包版本或已经失效的选择自动迁移到当前版本。
    // marker 引入前项目没有内核选择界面，因此旧 schema 可安全视为跟随随包版本。
    let bundled_version = default_mihomo_version();
    let follows_bundled = config
        .bundled_mihomo_version
        .as_deref()
        .is_none_or(|previous| config.mihomo_version == previous);
    let selected_available = crate::kernel::is_available(&paths, &config.mihomo_version);
    let mut config_changed = false;
    if (follows_bundled || !selected_available) && config.mihomo_version != bundled_version {
        config.mihomo_version.clone_from(&bundled_version);
        config_changed = true;
    }
    if config.bundled_mihomo_version.as_deref() != Some(&bundled_version) {
        config.bundled_mihomo_version = Some(bundled_version);
        config_changed = true;
    }
    if config.connection_columns.visible_count() == 0 {
        config.connection_columns.ensure_any_visible();
        config_changed = true;
    }
    if config_changed {
        config.save(config_path)?;
    }

    Ok(LoadedConfig {
        config,
        paths,
        geodata_info,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间应晚于 UNIX_EPOCH")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "pure-clash-config-{name}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn creates_directories_and_default_config() {
        let root = test_dir("create");
        let loaded = load_or_create_in(&root).expect("应完成首次配置初始化");

        assert_eq!(loaded.config.theme, Theme::Light);
        assert_eq!(loaded.config.language, Language::Chinese);
        assert_eq!(
            loaded.config.mihomo_version,
            env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION")
        );
        assert!(root.join("config/app.json").is_file());
        assert!(root.join("data").is_dir());
        assert!(root.join("config/mihomo/default.yaml").is_file());
        assert!(root.join("data/mihomo").is_dir());
        assert_eq!(
            fs::read_to_string(root.join("config/mihomo/default.yaml"))
                .expect("应读取默认 Mihomo 配置"),
            DEFAULT_MIHOMO_CONFIG
        );

        let persisted: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(root.join("config/app.json")).expect("应读取默认配置文件"),
        )
        .expect("默认配置文件应是有效 JSON");
        assert_eq!(
            persisted["mihomo_version"],
            env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION")
        );

        fs::remove_dir_all(root).expect("应清理测试目录");
    }

    #[test]
    fn loads_theme_and_defaults_missing_fields() {
        let root = test_dir("load");
        fs::create_dir_all(root.join("config")).expect("应创建测试配置目录");
        fs::write(root.join("config/app.json"), r#"{"theme":"light"}"#).expect("应写入测试配置");

        let loaded = load_or_create_in(&root).expect("应读取已有配置");
        assert_eq!(loaded.config.theme, Theme::Light);
        assert_eq!(loaded.config.language, Language::Chinese);
        assert_eq!(
            loaded.config.mihomo_version,
            env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION")
        );

        fs::write(root.join("config/app.json"), r#"{"language":"en-US"}"#).expect("应写入英文配置");
        let english = load_or_create_in(&root).expect("应读取英文语言配置");
        assert_eq!(english.config.language, Language::English);

        fs::write(root.join("config/app.json"), "{}\n").expect("应写入缺省字段配置");
        let defaulted = load_or_create_in(&root).expect("缺少字段时应使用默认值");
        assert_eq!(defaulted.config.theme, Theme::Light);
        assert_eq!(
            defaulted.config.mihomo_version,
            env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION")
        );

        fs::remove_dir_all(root).expect("应清理测试目录");
    }

    #[test]
    fn saves_config_changes_immediately() {
        let root = test_dir("save");
        let mut loaded = load_or_create_in(&root).expect("应完成配置初始化");
        let custom_kernel = root
            .join("kernel/test-version")
            .join(crate::platform::kernel_binary_name());
        fs::create_dir_all(custom_kernel.parent().unwrap()).expect("应创建自定义内核目录");
        fs::write(&custom_kernel, b"custom-kernel").expect("应创建自定义内核文件");
        loaded.config.theme = Theme::Light;
        loaded.config.language = Language::English;
        loaded.config.mihomo_version = "test-version".to_owned();
        loaded
            .config
            .save(&loaded.paths.config_file)
            .expect("应立即保存配置变更");

        let reloaded = load_or_create_in(&root).expect("应重新读取已保存配置");
        assert_eq!(reloaded.config.theme, Theme::Light);
        assert_eq!(reloaded.config.language, Language::English);
        assert_eq!(reloaded.config.mihomo_version, "test-version");

        fs::remove_dir_all(root).expect("应清理测试目录");
    }

    #[test]
    fn system_proxy_state_survives_config_save_and_legacy_defaults() {
        let empty_config: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(!empty_config.system_proxy);
        assert!(!AppConfig::default().system_proxy);

        let mut config = AppConfig::default();
        config.system_proxy = true;
        let root = test_dir("system-proxy-config");
        fs::create_dir_all(&root).unwrap();
        let file = root.join("app.json");
        config.save(&file).unwrap();
        let restored: AppConfig = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
        assert!(restored.system_proxy);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tun_stack_defaults_to_mips_and_survives_config_save() {
        let empty_config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(empty_config.tun_stack, TunStack::Mips);
        assert_eq!(AppConfig::default().tun_stack, TunStack::Mips);

        let root = test_dir("tun-stack-config");
        fs::create_dir_all(&root).unwrap();
        let file = root.join("app.json");
        for stack in TunStack::all() {
            let mut config = AppConfig::default();
            config.tun_stack = stack;
            config.save(&file).unwrap();
            let raw = fs::read_to_string(&file).unwrap();
            let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(json["tun_stack"], stack.as_str());
            let restored: AppConfig = serde_json::from_str(&raw).unwrap();
            assert_eq!(restored.tun_stack, stack);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn selected_nodes_survive_config_save_and_legacy_defaults() {
        // 旧配置无需迁移；按完整名称保存，中文与特殊字符都必须无损回读。
        let mut config: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(config.selected_nodes.is_empty());
        config
            .selected_nodes
            .insert("GLOBAL".into(), "香港 / 01".into());
        config
            .selected_nodes
            .insert("代理选择".into(), "日本 #2".into());
        let root = test_dir("selected-nodes");
        fs::create_dir_all(&root).unwrap();
        let file = root.join("app.json");
        config.save(&file).unwrap();
        let restored: AppConfig = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(restored.selected_nodes, config.selected_nodes);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn migrates_legacy_bundled_kernel_version_but_preserves_installed_custom_version() {
        let root = test_dir("kernel-migration");
        fs::create_dir_all(root.join("config")).expect("应创建测试配置目录");
        fs::write(
            root.join("config/app.json"),
            r#"{"mihomo_version":"1.18.0"}"#,
        )
        .expect("应写入旧 schema 配置");

        let migrated = load_or_create_in(&root).expect("应迁移旧随包内核版本");
        let bundled = env!("PURE_CLASH_DEFAULT_MIHOMO_VERSION");
        assert_eq!(migrated.config.mihomo_version, bundled);
        assert_eq!(
            migrated.config.bundled_mihomo_version.as_deref(),
            Some(bundled)
        );

        let mut following = migrated.config.clone();
        following.mihomo_version = "previous-bundled".to_owned();
        following.bundled_mihomo_version = Some("previous-bundled".to_owned());
        following.save(&root.join("config/app.json")).unwrap();
        let upgraded = load_or_create_in(&root).expect("应迁移仍跟随上次随包版本的配置");
        assert_eq!(upgraded.config.mihomo_version, bundled);

        let custom_version = "custom-version";
        let custom_kernel = root
            .join("kernel")
            .join(custom_version)
            .join(crate::platform::kernel_binary_name());
        fs::create_dir_all(custom_kernel.parent().unwrap()).expect("应创建自定义内核目录");
        fs::write(custom_kernel, b"custom-kernel").expect("应创建自定义内核文件");
        let mut custom = upgraded.config;
        custom.mihomo_version = custom_version.to_owned();
        custom.save(&root.join("config/app.json")).unwrap();

        let reloaded = load_or_create_in(&root).expect("应保留仍可用的自定义内核");
        assert_eq!(reloaded.config.mihomo_version, custom_version);
        fs::remove_dir_all(root).expect("应清理测试目录");
    }

    #[test]
    fn preserves_existing_default_mihomo_config() {
        let root = test_dir("preserve-mihomo");
        let config_dir = root.join("config/mihomo");
        fs::create_dir_all(&config_dir).expect("应创建 Mihomo 测试配置目录");
        let custom = "mode: direct\n";
        fs::write(config_dir.join("default.yaml"), custom).expect("应写入用户配置");

        load_or_create_in(&root).expect("应完成配置初始化");
        assert_eq!(
            fs::read_to_string(config_dir.join("default.yaml")).expect("应读取用户配置"),
            custom
        );

        fs::remove_dir_all(root).expect("应清理测试目录");
    }

    #[test]
    fn app_paths_use_platform_neutral_relative_layout() {
        let root = PathBuf::from(r"C:\Pure Clash");
        let paths = AppPaths::portable(&root);
        assert_eq!(paths.config_file, root.join("config/app.json"));
        assert_eq!(paths.data_dir, root.join("data"));
        assert_eq!(
            paths.default_mihomo_config_file,
            root.join("config/mihomo/default.yaml")
        );
        assert_eq!(paths.mihomo_data_dir, root.join("data/mihomo"));
        assert_eq!(paths.kernel_dir, root.join("kernel"));
        assert!(paths.config_display().contains("config"));
        assert!(paths.data_display().contains("data"));
    }

    #[test]
    fn inbound_config_and_proxy_env_commands_cover_all_shells_and_protocols() {
        let cfg = InboundConfig::default();
        assert_eq!(cfg.port, 7890);
        assert_eq!(cfg.protocol, InboundProtocol::Mixed);
        assert!(!cfg.allow_lan);
        assert_eq!(cfg.listen_addr(), "127.0.0.1");
        assert_eq!(cfg.bind_address(), "127.0.0.1");
        assert_eq!(cfg.local_proxy_url(), "http://127.0.0.1:7890");

        let lan_socks = InboundConfig {
            port: 7895,
            protocol: InboundProtocol::Socks,
            allow_lan: true,
        };
        assert_eq!(lan_socks.listen_addr(), "0.0.0.0");
        assert_eq!(lan_socks.bind_address(), "*");
        assert_eq!(lan_socks.local_proxy_url(), "socks5://127.0.0.1:7895");

        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::PowerShell,
                "127.0.0.1",
                7890,
                InboundProtocol::Mixed
            ),
            r#"$env:HTTP_PROXY="http://127.0.0.1:7890"; $env:HTTPS_PROXY="http://127.0.0.1:7890""#
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Cmd,
                "127.0.0.1",
                7890,
                InboundProtocol::Mixed
            ),
            "set http_proxy=http://127.0.0.1:7890\r\nset https_proxy=http://127.0.0.1:7890"
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Bash,
                "127.0.0.1",
                7890,
                InboundProtocol::Mixed
            ),
            "export https_proxy=http://127.0.0.1:7890 http_proxy=http://127.0.0.1:7890 all_proxy=socks5://127.0.0.1:7890"
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Fish,
                "127.0.0.1",
                7890,
                InboundProtocol::Mixed
            ),
            "set -x http_proxy http://127.0.0.1:7890; set -x https_proxy http://127.0.0.1:7890"
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Nushell,
                "127.0.0.1",
                7890,
                InboundProtocol::Mixed
            ),
            r#"load-env { http_proxy: "http://127.0.0.1:7890", https_proxy: "http://127.0.0.1:7890" }"#
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Bash,
                "127.0.0.1",
                7891,
                InboundProtocol::Http
            ),
            "export https_proxy=http://127.0.0.1:7891 http_proxy=http://127.0.0.1:7891"
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::PowerShell,
                "127.0.0.1",
                7892,
                InboundProtocol::Socks
            ),
            r#"$env:HTTP_PROXY="socks5://127.0.0.1:7892"; $env:HTTPS_PROXY="socks5://127.0.0.1:7892"; $env:ALL_PROXY="socks5://127.0.0.1:7892""#
        );
        assert_eq!(
            format_proxy_env_command(
                ProxyEnvShell::Bash,
                "192.168.1.20",
                7890,
                InboundProtocol::Mixed
            ),
            "export https_proxy=http://192.168.1.20:7890 http_proxy=http://192.168.1.20:7890 all_proxy=socks5://192.168.1.20:7890"
        );
        assert_eq!(
            format_proxy_env_command(ProxyEnvShell::Bash, "fd00::1", 7890, InboundProtocol::Http),
            "export https_proxy=http://[fd00::1]:7890 http_proxy=http://[fd00::1]:7890"
        );
    }

    #[test]
    fn effective_proxy_env_host_and_lan_ip_persistence() {
        assert_eq!(
            effective_proxy_env_host(false, Some("192.168.1.20")),
            "127.0.0.1"
        );
        assert_eq!(effective_proxy_env_host(true, None), "127.0.0.1");
        assert_eq!(effective_proxy_env_host(true, Some("")), "127.0.0.1");
        assert_eq!(effective_proxy_env_host(true, Some("  ")), "127.0.0.1");
        assert_eq!(
            effective_proxy_env_host(true, Some(" 192.168.1.20 ")),
            "192.168.1.20"
        );

        let dir = test_dir("lan-ip-persist");
        let loaded = load_or_create_in(&dir).expect("应能初始化配置");
        assert_eq!(loaded.config.proxy_env_lan_ip, None);

        let mut updated = loaded.config;
        updated.proxy_env_lan_ip = Some("192.168.1.20".to_owned());
        updated
            .save(&loaded.paths.config_file)
            .expect("应能保存局域网代理 IP");

        let reloaded = load_or_create_in(&dir).expect("应能重新读取配置");
        assert_eq!(
            reloaded.config.proxy_env_lan_ip.as_deref(),
            Some("192.168.1.20")
        );
        fs::remove_dir_all(dir).expect("应清理测试目录");
    }

    #[test]
    fn connection_columns_keep_at_least_one_visible_and_persist() {
        let mut columns = ConnectionColumns::default();
        assert!(columns.is_all_visible());
        assert_eq!(columns.visible_count(), ConnectionColumn::ALL.len());

        // 依次隐藏除 Target 之外的所有列，最后尝试隐藏 Target 应被拒绝。
        for col in [
            ConnectionColumn::Process,
            ConnectionColumn::Chain,
            ConnectionColumn::Rule,
            ConnectionColumn::DownloadSpeed,
            ConnectionColumn::UploadSpeed,
            ConnectionColumn::Download,
            ConnectionColumn::Upload,
        ] {
            assert!(columns.toggle(col));
        }
        assert_eq!(columns.visible_count(), 1);
        assert!(!columns.toggle(ConnectionColumn::Target));
        assert!(columns.target);

        let dir = test_dir("connection-columns");
        let loaded = load_or_create_in(&dir).expect("应能初始化配置");
        assert!(loaded.config.connection_columns.is_all_visible());

        // 模拟外部将所有列都改成 false 时，加载阶段自动兜底恢复目标列。
        let mut broken = loaded.config;
        broken.connection_columns = ConnectionColumns {
            process: false,
            target: false,
            chain: false,
            rule: false,
            download_speed: false,
            upload_speed: false,
            download: false,
            upload: false,
        };
        broken
            .save(&loaded.paths.config_file)
            .expect("应能写入测试配置");

        let reloaded = load_or_create_in(&dir).expect("应能重新加载配置");
        assert!(reloaded.config.connection_columns.target);
        assert_eq!(reloaded.config.connection_columns.visible_count(), 1);
        fs::remove_dir_all(dir).expect("应清理测试目录");
    }
}
