#![allow(dead_code, private_interfaces)]
extern crate self as shop_data_client;
pub mod login_state {
    use serde::{Deserialize, Serialize};
    include!("login.rs");
}
pub mod args;
pub mod auth;
mod douyin;
mod invoice;
mod kuaishou;
mod kuaishou_orders;
mod kuaishou_parcels;
pub mod model;
mod pinduoduo;
mod stockin;
mod transport;
mod wangdiantong;
mod wdt;
