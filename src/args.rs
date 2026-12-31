use chrono::NaiveDate;
use clap::{Args, Parser, Subcommand};
use crate::model::{parse_date, KuaishouRefundBasis, Platform};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "omnishop",
    version,
    about = "OmniShop CLI · 抖店、拼多多、快手、旺店通账号管理与只读查询"
)]
pub struct Cli {
    /// 业务查询只使用独立 HTTP。登录和复验单独打开窗口。
    #[arg(long, global = true, value_parser = ["http"], default_value = "http")]
    pub mode: String,
    /// 已核验的本地绑定编号，不接受手机号、店名或授权内容
    #[arg(long, global = true)]
    pub binding: Option<String>,
    /// 仅本次通过本机无回显控制台解锁。禁止在参数中传密钥
    #[arg(long, global = true)]
    pub unlock: bool,
    /// 用当前 Windows 用户管理本机登录会话，无需手动解锁
    #[arg(long, global=true, conflicts_with="unlock")]
    pub windows_user: bool,
    /// 省略 stderr 的进度事件
    #[arg(long, global = true)]
    pub quiet: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// account add 添加新店，account manage 管理已有登录
    #[command(subcommand, after_help = "新店运行 omnishop account add，登录后在官网选店。\n已有店铺运行 omnishop account manage，或直接使用保存的绑定查询。")]
    Account(AccountCommand),
    /// 快手小店商家后台，仅使用独立 HTTP 只读查询
    #[command(subcommand)]
    Kuaishou(KuaishouCommand),
    /// 拼多多商家后台和多多客服，仅使用独立 HTTP 只读查询
    #[command(subcommand, visible_alias="pinduoduo")]
    Pdd(PddCommand),
    /// 旺店通 ERP 只读查询：库存、订单、货品档案、仓库、面单、规格、组合装、入库、出库、调拨、库存台账
    #[command(subcommand, visible_alias="wangdiantong")]
    Wdt(WdtSubCommand),
    /// 飞鸽客服数据，只读查询接待、个人绩效、质检、历史聊天和工单
    #[command(subcommand)]
    Feige(FeigeCommand),
    /// 抖店商家工作台，只读查询订单、包裹中心、售后、评价、开票和飞鸽
    #[command(subcommand,visible_alias="doudian")]
    Douyin(CompassCommand),
    /// 抖店电商罗盘，列出店铺、板块和接口，查询昨日数据
    #[command(subcommand)]
    Compass(CompassCommand),
    /// 列出本机已保存的店铺及默认采集选择
    Shops {
        #[arg(long, value_enum)]
        platform: Option<Platform>,
    },
    /// 查看、检查或移除本地授权档案
    #[command(subcommand)]
    Auth(AuthCommand),
    /// 在独立窗口打开平台官网。旺店通、抖店及拼多多核对身份后保存会话
    Login {
        /// 在官方登录页登录，短信、滑块、协议和选店由本人完成
        #[arg(long)]
        open_official: bool,
        #[arg(long, hide = true, requires = "open_official", conflicts_with = "binding")]
        client_input: bool,
        #[arg(long, value_enum)]
        platform: Platform,
        #[arg(long, value_parser = shop_name)]
        shop: Option<String>,
        #[arg(long, value_name = "EXE")]
        browser: Option<PathBuf>,
        #[arg(long, value_name = "DIR")]
        profile_dir: Option<PathBuf>,
        #[arg(long, value_name = "SECONDS", default_value_t = 600, value_parser = login_timeout)]
        login_timeout: u64,
        #[arg(long, conflicts_with = "no_save_login")]
        save_login: bool,
        #[arg(long)]
        no_save_login: bool,
    },
    /// 兼容采集入口，罗盘可使用 compass get 简化调用
    Collect(Collect),
    /// 旧凭据语法，仅 list 可查看脱敏状态，不再保存密码
    Cred(Cred),
    /// 旺店通 ERP 只读查询仓库、货品库存、已有入库单及明细
    Stockin(Stockin),
}

#[derive(Subcommand)]
pub enum AccountCommand {
    /// 首次添加只需登录账号，在官网手动选店
    Add {
        /// 可省略，也可使用 pdd、wdt 或中文平台名
        #[arg(long,value_enum)]
        platform: Option<Platform>,
        /// 兼容已有脚本。仅核对最终身份，不替你选店
        #[arg(long,hide=true,value_parser=shop_name)]
        shop: Option<String>,
    },
    /// 复验、重登或用已保存的抖店账号再加一家店
    Manage { #[arg(long,value_enum)] platform: Option<Platform> },
    /// 列出四个平台的账号和店铺绑定
    List { #[arg(long,value_enum)] platform: Option<Platform> },
    /// 查看最后一次记录的核验状态，不发出请求
    Status { #[arg(long,value_enum)] platform: Option<Platform> },
    /// 直接登录新账号。省略平台时进入添加向导
    Login { #[arg(long,value_enum)] platform: Option<Platform>,
        /// 仅用于核对登录结果，首次选店由本人在官网完成
        #[arg(long,value_parser=shop_name)] shop: Option<String> },
    /// 抖店可用 --binding 复用已保存的账号，在官网手动选择另一家店
    AddShop { #[arg(long,value_enum)] platform: Option<Platform>,
        #[arg(long,value_parser=shop_name,conflicts_with="next")] shop: Option<String>,
        #[arg(long,hide=true)] next: bool },
    /// 按 --shop 或 --binding 复验。抖店会同时复验已绑定的罗盘
    Check { #[arg(long,value_enum)] platform: Platform,
        #[arg(long,value_parser=shop_name,conflicts_with="binding")] shop: Option<String>,
        /// 抖店工作台或旺店通。仅用已保存的 HTTP 会话核对身份，不启动登录窗口。
        #[arg(long)] http_only: bool,
        /// 只复验本店的电商罗盘档案，不提交密码或勾选协议。
        #[arg(long,conflicts_with="http_only")] compass_only: bool },
    /// 按 --shop 或 --binding 重新登录，核验通过才更新
    Relogin { #[arg(long,value_enum)] platform: Platform,
        #[arg(long,value_parser=shop_name,conflicts_with="binding")] shop: Option<String> },
    /// 指定 --binding 和 --confirm 移除本地绑定
    Remove { #[arg(long,value_enum)] platform: Platform, #[arg(long,required=true)] confirm: bool },
}

#[derive(Subcommand)]
pub enum KuaishouCommand {
    /// 本项目保存的快手小店账号
    Shops,
    /// 查看可查项目
    #[command(visible_alias="catalog")]
    List { section: Option<String> },
    /// 打开快手官网登录，核对店铺后保存会话
    Login {
        /// 可选，仅校验最终店铺名称，首次登录由本人选店
        #[arg(long,value_parser=shop_name)]
        shop: Option<String>,
        /// 仅通过标准输入管道接收登录表单
        #[arg(long,hide=true)]
        client_input: bool,
    },
    /// 使用已保存的登录档案复验指定店铺
    Check {
        #[arg(long,value_parser=shop_name,conflicts_with="binding",required_unless_present="binding")]
        shop: Option<String>,
    },
    /// 重新登录并核对原店
    Relogin,
    /// 移除本地快手账号和登录档案
    Remove {
        #[arg(long)]
        confirm: bool,
    },
    /// 读取快手小店成交、退款、成交趋势和退款趋势，默认北京时间昨天
    #[command(visible_alias="collect")]
    Get {
        /// 查询短名、分组 daily 或 all，逗号分隔
        #[arg(value_delimiter=',',required=true,num_args=1..)]
        targets: Vec<String>,
        /// 完整店名，可重复指定
        #[arg(long,value_parser=shop_name,conflicts_with_all=["all_shops","binding"])]
        shop: Vec<String>,
        /// 逐家查询已保存的快手店铺
        #[arg(long,conflicts_with="binding")]
        all_shops: bool,
        /// 北京时间 YYYY-MM-DD，默认昨天
        #[arg(long,value_parser=parse_date)]
        date: Option<NaiveDate>,
        /// 趋势列表最多返回 1 到 500 行
        #[arg(long,default_value_t=200,value_parser=clap::value_parser!(u32).range(1..=500))]
        limit: u32,
        #[arg(long,value_name="FILE")]
        output: Option<PathBuf>,
    },
    /// 读取快手客服端（快语客服工作台）只读数据，默认北京时间昨天
    Cs {
        /// 视图：staff|core|core-trend|efficiency|realtime|examine|sale|consult|task
        view: String,
        /// 完整店名（或改用全局 --binding 绑定编号）
        #[arg(long,value_parser=shop_name,conflicts_with="binding",required_unless_present="binding")]
        shop: Option<String>,
        /// 北京时间 YYYY-MM-DD，默认昨天
        #[arg(long,value_parser=parse_date)]
        date: Option<NaiveDate>,
        /// 分页：页码（examine / sale，默认 1）
        #[arg(long,default_value_t=1)]
        page: u32,
        /// 分页：每页条数（examine / sale，默认 10）
        #[arg(long,default_value_t=10)]
        page_size: u32,
        /// 客服 id（elementId），sale 明细按 staffIds 筛选
        #[arg(long)]
        staff_id: Option<String>,
        #[arg(long,value_name="FILE")]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum PddCommand {
    /// 本项目保存的登录和本机已登记的拼多多店铺
    Shops,
    /// 查看可查项目，可按板块筛选
    #[command(visible_alias="catalog")]
    List { section: Option<String> },
    /// 打开拼多多官网扫码或手动登录，核对店铺后保存在本机
    Login {
        #[arg(long,value_parser=shop_name,conflicts_with="client_input")]
        shop: Option<String>,
        #[arg(long,hide=true)]
        client_input: bool,
    },
    /// 在可见窗口复验指定店铺并更新独立 HTTP 会话
    Check {
        #[arg(long,value_parser=shop_name,conflicts_with="binding",required_unless_present="binding")]
        shop: Option<String>,
    },
    /// 使用本项目保存的登录资料，在新窗口重新登录并核对原店
    Relogin,
    /// 只移除本项目建立的档案。旧版的登记记录不可在此删除
    Remove {
        #[arg(long)]
        confirm: bool,
    },
    /// 读取商家后台报表与业务列表，默认北京时间昨天
    #[command(visible_alias="collect")]
    Get {
        /// 板块名、查询短名或 all，逗号分隔
        #[arg(value_delimiter=',',required=true,num_args=1..)]
        targets: Vec<String>,
        /// 完整店名，可重复指定
        #[arg(long,value_parser=shop_name,conflicts_with_all=["all_shops","binding"])]
        shop: Vec<String>,
        /// 逐家查询已登记店铺，平台要求验证时停止
        #[arg(long,conflicts_with="binding")]
        all_shops: bool,
        /// 北京时间 YYYY-MM-DD，默认昨天。快照指标保留平台实际日期
        #[arg(long,value_parser=parse_date)]
        date: Option<NaiveDate>,
        /// 业务列表每项最多返回 1 到 500 条，另有总数和是否截断标记
        #[arg(long,default_value_t=10,value_parser=clap::value_parser!(u32).range(1..=500))]
        limit: u32,
        #[arg(long,value_name="FILE")]
        output: Option<PathBuf>,
    },
    /// 多多客服按日查询聊天对象，显式加 --with-messages 才读取正文
    Sessions {
        #[command(flatten)]
        filter: PddChat,
        /// 本地筛选本页已读正文，total 仍为未筛选的聊天对象总数
        #[arg(long,value_parser=chat_filter,requires="with_messages")]
        keyword: Option<String>,
        #[arg(long,default_value_t=10,value_parser=clap::value_parser!(u32).range(1..=20))]
        page_size: u32,
        #[arg(long)]
        with_messages: bool,
    },
    /// 在同店同日的历史会话列表中定位后查看消息
    #[command(visible_alias="chat")]
    SessionDetail {
        #[command(flatten)]
        filter: PddChat,
        #[arg(long,visible_alias="uid",value_parser=pdd_conversation)]
        conversation_id: String,
        #[arg(long,default_value_t=10,value_parser=clap::value_parser!(u32).range(1..=20))]
        page_size: u32,
        #[arg(long,default_value_t=0)]
        offset: u32,
    },
    /// 只读查看申请日内某个订单的待开票明细，不操作开票
    InvoiceDetail {
        #[command(flatten)]
        scope: ChatScope,
        #[arg(long,value_parser=pdd_order)]
        order_id: String,
    },
    /// 按订单号在聊天记录页面查询
    OrderHistory {
        #[command(flatten)]
        scope: ChatScope,
        #[arg(long,value_parser=pdd_order)]
        order_id: String,
        #[arg(long,default_value_t=0)]
        offset: u32,
    },
}

#[derive(Args)]
pub struct PddChat {
    #[command(flatten)]
    pub scope: ChatScope,
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u32).range(1..=50))]
    pub page: u32,
    /// 客服编号，按平台 mmsId 筛选
    #[arg(long,value_parser=chat_filter)]
    pub staff: Option<String>,
}

fn pdd_conversation(s: &str) -> Result<String,String> {
    let parts:Vec<_>=s.split(':').collect();
    if let [id,date,uid]=parts.as_slice(){
        conversation_number(id)?;
        conversation_number(uid)?;
        if date.len()==8 && date.bytes().all(|v|v.is_ascii_digit()) {
            return Ok(s.to_owned());
        }
        return Err("会话日期无效".into())
    }
    conversation_number(s)
}

fn pdd_order(s: &str) -> Result<String,String> {
    let valid = s.split_once('-').is_some_and(|(day,n)| day.len()==6 && n.len()==15
        && day.bytes().chain(n.bytes()).all(|b| b.is_ascii_digit()));
    if !valid { return Err("请填写完整的拼多多订单号".into()) }
    Ok(s.to_owned())
}

#[derive(Subcommand)]
pub enum FeigeCommand {
    #[command(flatten)]
    Report(CompassCommand),
    /// 分页查询会话，加 --with-messages 才读取正文
    Sessions {
        #[command(flatten)]
        scope: ChatScope,
        /// 客服昵称，由飞鸽筛选
        #[arg(long, value_parser=chat_filter)]
        staff: Option<String>,
        /// 聊天关键词，由飞鸽筛选
        #[arg(long, value_parser=chat_filter)]
        keyword: Option<String>,
        #[arg(long, default_value_t=1, value_parser=clap::value_parser!(u32).range(1..=100000))]
        page: u32,
        #[arg(long, default_value_t=10, value_parser=clap::value_parser!(u32).range(1..=20))]
        page_size: u32,
        #[arg(long)]
        with_messages: bool,
    },
    /// 按店铺、日期和会话编号查看聊天记录
    #[command(visible_alias="chat")]
    SessionDetail {
        #[command(flatten)]
        scope: ChatScope,
        #[arg(long, value_parser=conversation_number)]
        conversation_id: String,
        /// 按时间从早到晚跳过的消息数，续读时使用 nextOffset
        #[arg(long, default_value_t=0)]
        offset: u32,
    },
}

#[derive(Args)]
pub struct ChatScope {
    /// 一次只查一家店，或用全局 --binding
    #[arg(long, value_parser=shop_name, required_unless_present="binding", conflicts_with="binding")]
    pub shop: Option<String>,
    /// 北京时间业务日期 YYYY-MM-DD，默认昨天。发票按申请日，聊天按消息日期
    #[arg(long, value_parser=parse_date)]
    pub date: Option<NaiveDate>,
    /// 另存本地 JSON，含聊天内容时请妥善保管
    #[arg(long)]
    pub output: Option<PathBuf>,
}

fn chat_filter(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 80 || s.chars().any(char::is_control) {
        return Err("筛选词应为 1 到 80 个字符".into());
    }
    Ok(s.to_owned())
}

fn conversation_number(s: &str) -> Result<String, String> {
    if !(1..=20).contains(&s.len()) || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err("请从会话列表复制完整会话编号".into());
    }
    Ok(s.to_owned())
}

#[derive(Subcommand)]
pub enum CompassCommand {
    /// 查看本机抖店名称、绑定编号和当前平台的登录记录
    Shops,
    /// 离线列出板块和接口，可用中文或英文筛选
    #[command(visible_alias="catalog")]
    List { section: Option<String> },
    /// 只读查询。支持完整店名、全店或全局 --binding，三选一
    #[command(visible_alias="collect", after_help="示例：\n  .\\omnishop.exe feige get daily,staff --all-shops\n  .\\omnishop.exe douyin get 订单 --shop 店铺全名\n  .\\omnishop.exe douyin get aftersales.returns,invoices.pending --all-shops\n  .\\omnishop.exe compass get 交易,搜索 --all-shops\n  .\\omnishop.exe compass get all --all-shops --output report.json")]
    Get(CompassGet),
}

#[derive(Args)]
pub struct CompassGet {
    /// 板块名、接口短名或 all，可用逗号分隔
    #[arg(value_delimiter=',',required=true,num_args=1..)]
    pub targets: Vec<String>,
    /// 完整店名，可重复指定
    #[arg(long,value_parser=shop_name,conflicts_with="all_shops")]
    pub shop: Vec<String>,
    /// 依次采集当前平台已保存会话的店铺
    #[arg(long)]
    pub all_shops: bool,
    /// 仅支持北京时间昨天，格式 YYYY-MM-DD
    #[arg(long,value_parser=parse_date)]
    pub date: Option<NaiveDate>,
    /// 另存 UTF-8 JSON 文件，不覆盖已有文件
    #[arg(long,value_name="FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum AuthCommand {
    /// 复验抖店工作台和已保存的罗盘登录，不提交密码
    CheckSession,
    /// 用该抖店会话保存的账号重新登录，验证通过才替换会话
    Relogin,
    /// 单独登录电商罗盘商家入口，仅限指定抖店档案
    CompassLogin {
        /// 同意使用该档案的邮箱密码并勾选罗盘的两项协议
        #[arg(long, required=true)]
        confirm:bool,
    },
    /// 用已保存的抖店账号在新窗口添加另一家店，不替换原绑定
    AddShop {
        /// 使用原账号登录，由本人在官网选择新店
        #[arg(long,required=true)]
        next: bool,
    },
    /// 首次初始化当前隔离目录的加密库，需 --unlock 并两次输入口令
    Init,
    /// 列出本地绑定编号和状态，不显示原始身份或凭据
    List,
    /// 使用 --binding 查看档案，可用 --scope 检查某项权限
    Status {
        #[arg(long)]
        scope: Option<String>,
    },
    /// 注销本地授权并废弃缓存。不会替代平台端撤销
    #[command(alias = "logout", alias = "revoke")]
    Remove {
        #[arg(long)]
        confirm: bool,
    },
}

#[derive(Args)]
pub struct Stockin {
    #[command(subcommand)]
    pub command: StockinCommand,
}

#[derive(Subcommand)]
pub enum WdtSubCommand {
    /// 核验旧版本机会话并迁入当前 Windows 用户的加密账号库
    MigrateSession,
    /// 打开旺店通（慧策 ERP）登录窗口，登录后保存只读会话
    Login {
        /// 等待本人登录的秒数
        #[arg(long, default_value_t = 600, value_parser = login_timeout)]
        login_timeout: u64,
    },
    /// 仓库信息查询
    Warehouses {
        /// 包含停用仓库
        #[arg(long)]
        include_disabled: bool,
    },
    /// 库存查询
    Stock {
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        page: u32,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..))]
        page_size: u32,
        /// 规格名称模糊关键词（兼容旧写法，等同 --sku-keyword）
        #[arg(long)]
        keyword: Option<String>,
        /// 仓库 ID（warehouseIds，可重复）
        #[arg(long)]
        warehouse_id: Vec<String>,
        /// 仓库分组 ID（warehouseGroupIds，可重复）
        #[arg(long)]
        warehouse_group_id: Vec<String>,
        /// 编码条件字段：1 商家编码 2 货品编码 3 规格辅助码（有 --goods-keyword 时默认 1）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        goods_field: Option<u8>,
        /// 编码条件关键词；模糊查 goodsSearchKeywords，加 --goods-exact 精确匹配
        #[arg(long)]
        goods_keyword: Option<String>,
        /// 编码条件使用精确匹配（可逗号或换行分隔多个）
        #[arg(long)]
        goods_exact: bool,
        /// 规格条件字段：1 规格名称 2 规格简称（默认 1）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=2))]
        sku_field: Option<u8>,
        /// 规格条件关键词（规格名称或简称）
        #[arg(long)]
        sku_keyword: Option<String>,
        /// 规格条件使用精确匹配
        #[arg(long)]
        sku_exact: bool,
        /// 货品条件字段：1 货品名称 2 货品简称（默认 1）
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=2))]
        spu_field: Option<u8>,
        /// 货品条件关键词（货品名称或简称）
        #[arg(long)]
        spu_keyword: Option<String>,
        /// 货品条件使用精确匹配
        #[arg(long)]
        spu_exact: bool,
        /// 条码（barcodeNew）
        #[arg(long)]
        barcode: Option<String>,
        /// 默认货位（defaultSkuPosition）
        #[arg(long)]
        position: Option<String>,
        /// 是否有默认货位：true 或 false
        #[arg(long)]
        has_position: Option<String>,
        /// 是否存在库存差异数：true 或 false
        #[arg(long)]
        has_diff_stock: Option<String>,
        /// 库存条件：quality_gte/quality_lte/send_gte/send_lte/available_gte/available_lte/defect_gte/defect_lte/purchase_gte/purchase_lte
        #[arg(long)]
        stock_condition: Option<String>,
        /// 库存条件阈值（必须与 --stock-condition 同时使用）
        #[arg(long)]
        stock_value: Option<i64>,
        /// 商品标签 ID（labelList，可重复）
        #[arg(long)]
        label_id: Vec<String>,
        /// 排除商品标签 ID（excludeLabelList，可重复）
        #[arg(long)]
        exclude_label_id: Vec<String>,
        /// 品牌 ID（brandList，可重复）
        #[arg(long)]
        brand_id: Vec<String>,
        /// 商品状态：0 启用 2 已删除 4 已禁用 101 库存已删除（默认 0）
        #[arg(long, default_value_t = 0)]
        goods_status: i64,
        /// 货品分类路径，可重复，每项如 "1,2,3" 表示一条完整路径
        #[arg(long)]
        category_path_id: Vec<String>,
        /// 货品类型 spuGoodsType（原样传给接口，数字按数字发送）
        #[arg(long)]
        spu_goods_type: Option<String>,
        /// 仓库类型 warehouseTypes（可重复）
        #[arg(long)]
        warehouse_type: Vec<String>,
        /// 默认供应商类型 providerType（原样传给接口）
        #[arg(long)]
        provider_type: Option<i64>,
        /// 默认供应商 ID（providerIds，可重复）
        #[arg(long)]
        provider_id: Vec<String>,
        /// 供应商货品 ID（goodsProviderIds，可重复）
        #[arg(long)]
        goods_provider_id: Vec<String>,
        /// 规格自定义属性，格式 N=值，N 为 1–10，可重复
        #[arg(long)]
        prop: Vec<String>,
        /// 货品创建时间起（goodsCreateStartTime，如 "2026-12-01 00:00:00"）
        #[arg(long)]
        created_start: Option<String>,
        /// 货品创建时间止（goodsCreateEndTime）
        #[arg(long)]
        created_end: Option<String>,
        /// 排序：default/warehouse_sku/warehouse_short_name/warehouse_goods_name/stock_asc/stock_desc
        #[arg(long, default_value = "default")]
        sort: String,
        /// 额外筛选 JSON 对象，覆盖同名字段（用于高级筛选）
        #[arg(long)]
        filter_json: Option<String>,
        /// items 返回字段，逗号分隔的原始字段名；省略时返回全部库存字段
        #[arg(long)]
        fields: Option<String>,
    },
    /// 订单查询
    Orders {
        /// 页面标签，如 WAIT_CHECK（待审核）、WAIT_SELLER_SEND（待发货）等
        #[arg(long, default_value = "WAIT_CHECK")]
        tab: String,
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 货品档案查询（系统货品）
    Goods {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 货品规格查询（系统规格）
    Specs {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 组合装查询
    Combo {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 入库单查询（--detail 查单据详情与明细）
    Stockin {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
        /// 入库单 ID（stockinId），指定时查详情
        #[arg(long)]
        detail: Option<String>,
    },
    /// 出库单查询
    Stockout {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 调拨查询
    Transfer {
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 库存台账
    Ledger {
        /// 开始日期 YYYY-MM-DD（默认 30 天前）
        #[arg(long)]
        start: Option<String>,
        /// 结束日期 YYYY-MM-DD（默认今天）
        #[arg(long)]
        end: Option<String>,
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(long, default_value_t = 20)]
        page_size: u32,
    },
    /// 快递面单/物流轨迹查询
    Waybill {
        /// 快递单号
        logistics_no: String,
        /// 快递公司编码（订单查询里的 sysLogisticsCode，如 54）
        #[arg(long)]
        code: Option<String>,
    },
    /// 销售运营分析（saleGoodsOverview / saleGoodsAnalysis）
    SalesAnalysis {
        /// 日期 YYYY-MM-DD（默认北京时间昨天）
        #[arg(long)]
        date: Option<String>,
        /// 返回哪部分：all（默认）、overview 概览、detail 明细
        #[arg(long, default_value = "all")]
        part: String,
        /// 明细页码
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 明细每页条数
        #[arg(long, default_value_t = 50)]
        page_size: u32,
        /// 店铺 ID（shopIds，可重复）
        #[arg(long)]
        shop_id: Vec<String>,
        /// 仓库 ID（warehouseIds，可重复）
        #[arg(long)]
        warehouse_id: Vec<String>,
        /// 物流公司 ID（logisticsIds，可重复）
        #[arg(long)]
        logistics_id: Vec<String>,
        /// 分类 ID（classIds，可重复）
        #[arg(long)]
        class_id: Vec<String>,
        /// 品牌 ID（brandIds，可重复）
        #[arg(long)]
        brand_id: Vec<String>,
        /// 业务员 ID（salesmanId，可重复）
        #[arg(long)]
        salesman_id: Vec<String>,
        /// 主播 ID（anchorId，可重复）
        #[arg(long)]
        anchor_id: Vec<String>,
        /// 系统订单状态（omsOrderStatus，可重复）
        #[arg(long)]
        order_status: Vec<String>,
        /// 平台订单状态（platOrderStatus，可重复）
        #[arg(long)]
        plat_order_status: Vec<String>,
        /// 退款状态（mainRefundStatusList，可重复）
        #[arg(long)]
        refund_status: Vec<String>,
        /// 售后类型（refundType，可重复）
        #[arg(long)]
        refund_type: Vec<String>,
        /// 订单类型（orderTypes，可重复）
        #[arg(long)]
        order_type: Vec<String>,
        /// 标旗（remarkFlags，可重复）
        #[arg(long)]
        remark_flag: Vec<String>,
        /// 订单标签 ID（tradeLabelIds，可重复）
        #[arg(long)]
        trade_label_id: Vec<String>,
        /// 订单来源（orderFroms，可重复）
        #[arg(long)]
        order_from: Vec<String>,
        /// 省 ID（provinceIds，可重复）
        #[arg(long)]
        province_id: Vec<String>,
        /// 市 ID（cityIds，可重复）
        #[arg(long)]
        city_id: Vec<String>,
        /// 区 ID（regionIds，可重复）
        #[arg(long)]
        region_id: Vec<String>,
        /// 平台订单号（platOrderNo，可重复）
        #[arg(long)]
        plat_order_no: Vec<String>,
        /// 商品/赠品类型（isGift，可重复）
        #[arg(long)]
        is_gift: Vec<String>,
        /// 是否跟单：1 跟单 0 不跟单（默认 1）
        #[arg(long)]
        is_follow_order: Option<i64>,
        /// 口径 caliberType（默认 106）
        #[arg(long)]
        caliber_type: Option<String>,
        /// 主播类型 anchorType（默认 3）
        #[arg(long)]
        anchor_type: Option<i64>,
        /// 任意筛选项 JSON（与上面参数合并，同名覆盖；如 {"goods":{"goodsSearchField":1,"goodsSearchType":0,"goodsSearchKeywords":"x"}}）
        #[arg(long)]
        filter_json: Option<String>,
    },
}

#[derive(Args, Clone)]
pub struct StockinCommon {
    /// 已登记的旺店通店铺（租户）完整名称；本机仅登记 1 家旺店通店铺时可省略
    #[arg(long, value_parser = shop_name)]
    pub shop: Option<String>,
}

#[derive(Subcommand)]
pub enum StockinCommand {
    /// 查询旺店通已授权仓库列表
    Warehouses {
        #[command(flatten)]
        common: StockinCommon,
        /// 按仓库名称、编码或 ID 本地过滤
        #[arg(long)]
        keyword: Option<String>,
        /// 包含停用仓库（默认仅查询启用仓库 disabled=false）
        #[arg(long)]
        include_disabled: bool,
    },
    /// 查询目标仓库下货品的默认入库信息与当前库存（支持商家编码或条码）
    Sku {
        #[command(flatten)]
        common: StockinCommon,
        /// 仓库名称、仓库编码或仓库 ID
        #[arg(long, value_parser = non_empty_text)]
        warehouse: String,
        /// 商家编码、条码（69 码）或关键词
        #[arg(long, visible_alias = "sku", value_parser = non_empty_text)]
        keyword: String,
        /// 旺店通入库价口径 stockInPriceType，默认 1
        #[arg(long, default_value_t = 1)]
        price_type: u32,
    },
    /// 查询入库单列表或按备注（如供应商出库单号）查重（别名 check）
    #[command(visible_alias = "check")]
    List {
        #[command(flatten)]
        common: StockinCommon,
        /// 按备注关键词筛选或查重（例如供应商出库单号 MockKey001）
        #[arg(long)]
        remark: Option<String>,
        /// 页码，从 1 开始
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        page: u32,
        /// 每页条数（1-200），默认 20
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=200))]
        page_size: u32,
    },
    /// 按入库单 ID 查询单据详情与明细
    Detail {
        #[command(flatten)]
        common: StockinCommon,
        /// 旺店通入库单 ID（stockinId）
        #[arg(long, value_parser = non_empty_text)]
        stockin_id: String,
    },
}

#[derive(Args)]
pub struct Cred {
    #[command(subcommand)]
    pub command: CredCommand,
}

#[derive(Subcommand)]
pub enum CredCommand {
    /// 列出已保存的凭据元信息（不读取密码）
    List {
        /// 只列出该平台
        #[arg(long, value_enum)]
        platform: Option<Platform>,
    },
    /// 旧语法已停用，改用 auth status --binding
    Get {
        #[arg(long, value_enum)]
        platform: Platform,
        /// 店铺完整名称
        #[arg(long, value_parser = shop_name)]
        shop: String,
    },
    /// 仅识别旧语法，禁止保存账号密码或导入授权
    Set(CredSet),
    /// 禁止按店名删除，改用 auth remove --binding
    #[command(alias = "delete")]
    Remove {
        #[arg(long, value_enum)]
        platform: Platform,
        /// 店铺完整名称
        #[arg(long, value_parser = shop_name)]
        shop: String,
    },
}

#[derive(Args)]
pub struct CredSet {
    #[arg(long, value_enum)]
    pub platform: Platform,
    /// 店铺完整名称
    #[arg(long, value_parser = shop_name)]
    pub shop: String,
    /// 旧语法，禁止输入真实账号
    #[arg(long, value_parser = account_name)]
    pub account: Option<String>,
    /// 旧语法，禁止输入真实租户
    #[arg(long, value_parser = tenant_name)]
    pub tenant: Option<String>,
    /// 已停用，不读取密码
    #[arg(long)]
    pub password_stdin: bool,
}

#[derive(Args)]
pub struct Collect {
    /// 罗盘业务板块，默认全部（不含首页和数据工厂）
    #[arg(long,requires_all=["windows_user","binding","platform"],conflicts_with="compass_report",value_parser=["all","trade","live","video","card","search","product","marketing","experience","audience","market"])]
    pub section: Option<String>,
    /// 独立 HTTP 查询。trend 返回统计日次日与统计日的逐小时累计成交额，experience 返回统计日体验分
    #[arg(long, requires_all=["windows_user","binding","platform"],value_parser=["trend","experience","trade","common-config","data-range","dimensions","page-metric","libra","scene-metric","metric-config","bubble","content-detail","home-trend","profile-score","live-rooms","module-list","shop-rank","home-summary","category-mask","portrait-tags","content-list","content-card","operate-accounts","trade-pie","terminals","rights","score-overview","score-version"])]
    pub compass_report: Option<String>,
    /// 采集全部已添加店铺，可搭配 --platform
    #[arg(long, conflicts_with = "shop")]
    pub all: bool,
    /// 筛选平台。仅给平台时采集该平台全部已添加店铺
    #[arg(long, value_enum)]
    pub platform: Option<Platform>,
    /// 按完整店名采集。旺店通传登记的租户名。多店可重复使用 --shop
    #[arg(long, value_parser = shop_name)]
    pub shop: Vec<String>,
    /// 统计日，默认北京时间昨天
    #[arg(long, value_parser = parse_date, value_name = "YYYY-MM-DD")]
    pub date: Option<NaiveDate>,
    /// 仅支持 refund-day，payment-day 将拒绝
    #[arg(long, value_enum)]
    pub kuaishou_refund_basis: Option<KuaishouRefundBasis>,
    /// 保存报告的目录，文件自动命名
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<PathBuf>,
    /// 在 stdout 返回完整报告。默认返回逐店指标汇总，详细来源保存在报告文件中
    #[arg(long)]
    pub full: bool,
    /// 同时采集的店铺数，默认 5
    #[arg(long, value_name = "N", default_value_t = 5, value_parser = concurrency)]
    pub concurrency: usize,
    /// 包含抖店罗盘体验数据，省略时沿用设置
    #[arg(long, conflicts_with = "no_experience")]
    pub experience: bool,
    /// 只采集抖店经营指标，跳过罗盘体验数据
    #[arg(long)]
    pub no_experience: bool,
    // Accept the former read-only flag in existing scripts.
    #[arg(long, hide = true)]
    pub no_sync: bool,
}

pub(crate) fn shop_name(s: &str) -> Result<String, String> {
    let name = s.trim();
    if name.is_empty() {
        return Err("--shop 需要完整店名。".into());
    }
    if name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err("--shop 店名不能超过 128 个字符或包含控制字符。".into());
    }
    Ok(name.to_owned())
}

fn account_name(s: &str) -> Result<String, String> {
    let name = s.trim();
    if name.is_empty() {
        return Err("--account 需要账号名称。".into());
    }
    if name.chars().count() > 256 || name.chars().any(char::is_control) {
        return Err("--account 账号不能超过 256 个字符或包含控制字符。".into());
    }
    Ok(name.to_owned())
}

fn tenant_name(s: &str) -> Result<String, String> {
    let name = s.trim();
    if name.is_empty() {
        return Err("--tenant 需要卖家账号。".into());
    }
    if name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err("--tenant 卖家账号不能超过 128 个字符或包含控制字符。".into());
    }
    Ok(name.to_owned())
}

fn login_timeout(s: &str) -> Result<u64, String> {
    let secs = s
        .trim()
        .parse::<u64>()
        .map_err(|_| "--login-timeout 需要正整数秒数。".to_owned())?;
    (30..=86400)
        .contains(&secs)
        .then_some(secs)
        .ok_or_else(|| "--login-timeout 需在 30 到 86400 秒之间。".to_owned())
}

fn concurrency(s: &str) -> Result<usize, String> {
    let workers = s
        .trim()
        .parse::<usize>()
        .map_err(|_| "--concurrency 需要 1 到 8 之间的整数。".to_owned())?;
    (1..=8)
        .contains(&workers)
        .then_some(workers)
        .ok_or_else(|| "--concurrency 需要 1 到 8 之间的整数。".to_owned())
}

fn non_empty_text(s: &str) -> Result<String, String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err("参数不能为空。".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("参数不能包含控制字符。".into());
    }
    Ok(trimmed.to_owned())
}
