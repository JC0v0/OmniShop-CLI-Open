#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginChallenge {
    SliderCaptcha,
    ImageCaptcha,
    SmsVerification,
    QrVerification,
    ShopSelection,
    InvalidCredentials,
    AccountLocked,
    UnknownVerification,
}
