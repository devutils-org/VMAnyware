//! Internal exact-service secret storage; never an IPC credential passthrough.
use zeroize::Zeroizing;
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub(crate) enum StoreError {
    Missing,
    Unavailable,
}
pub(crate) trait Store: Send {
    fn read(&mut self, account: &str) -> Result<Zeroizing<Vec<u8>>, StoreError>;
    fn write(&mut self, account: &str, secret: &[u8]) -> Result<(), StoreError>;
    fn delete(&mut self, account: &str) -> Result<(), StoreError>;
}
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
pub(crate) use ios::IosStore;
