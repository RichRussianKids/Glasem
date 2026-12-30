use std::sync::atomic::{AtomicBool, Ordering};
static RUSSIAN: AtomicBool = AtomicBool::new(cfg!(test));
pub fn set(ru: bool) {
    RUSSIAN.store(ru, Ordering::Relaxed);
}
pub fn ru() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}
pub fn t(en: &'static str, ru_text: &'static str) -> &'static str {
    if ru() { ru_text } else { en }
}
#[macro_export]
macro_rules! localized{
 ($en:literal,$ru:literal $($args:tt)*)=>{if $crate::lang::ru(){format!($ru $($args)*)}else{format!($en $($args)*)}};
}
