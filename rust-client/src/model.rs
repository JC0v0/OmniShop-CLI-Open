use chrono::FixedOffset;
use serde::{Deserialize, Serialize};
pub type AppResult<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Douyin,
    Pinduoduo,
    Kuaishou,
    Wangdiantong,
}

impl Platform {
    pub fn label(self) -> &'static str {
        match self {
            Self::Douyin => "抖店",
            Self::Pinduoduo => "拼多多",
            Self::Kuaishou => "快手",
            Self::Wangdiantong => "旺店通",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Douyin => "douyin",
            Self::Pinduoduo => "pinduoduo",
            Self::Kuaishou => "kuaishou",
            Self::Wangdiantong => "wangdiantong",
        }
    }
}

pub fn shanghai() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}
