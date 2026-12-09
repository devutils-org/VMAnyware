//! App-owned, nonsynchronizing, device-only generic password entries on iOS.
use super::{Store, StoreError};
use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    data::CFData,
    dictionary::CFDictionary,
    string::CFString,
};
use security_framework::passwords::{self, PasswordOptions};
use security_framework_sys::{
    access_control::kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    base::{errSecDuplicateItem, errSecItemNotFound},
    item::*,
    keychain_item::{SecItemAdd, SecItemUpdate},
};
use zeroize::Zeroizing;

// The SDK exports this key, but security-framework-sys 2.17 omits its binding.
unsafe extern "C" {
    static kSecAttrAccessible: core_foundation::string::CFStringRef;
}
pub(crate) struct IosStore {
    service: &'static str,
}
impl IosStore {
    pub(crate) fn new(service: &'static str) -> Self {
        Self { service }
    }
    fn options(&self, account: &str) -> PasswordOptions {
        let mut options = PasswordOptions::new_generic_password(self.service, account);
        options.set_access_synchronized(Some(false));
        options.use_protected_keychain();
        options
    }
}

fn error(code: i32) -> StoreError {
    if code == errSecItemNotFound {
        StoreError::Missing
    } else {
        StoreError::Unavailable
    }
}

impl Store for IosStore {
    fn read(&mut self, account: &str) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        passwords::generic_password(self.options(account))
            .map(Zeroizing::new)
            .map_err(|err| error(err.code()))
    }
    fn write(&mut self, account: &str, secret: &[u8]) -> Result<(), StoreError> {
        // Updating only the exact item avoids a delete/add gap and reapplies protection.
        // Static Security constants are valid immortal CFString objects.
        let attributes: Vec<(CFString, CFType)> = unsafe {
            vec![
                (
                    CFString::wrap_under_get_rule(kSecValueData),
                    CFData::from_buffer(secret).into_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kSecAttrAccessible),
                    CFString::wrap_under_get_rule(kSecAttrAccessibleWhenUnlockedThisDeviceOnly)
                        .into_CFType(),
                ),
            ]
        };
        let query_pairs: Vec<(CFString, CFType)> = unsafe {
            vec![
                (
                    CFString::wrap_under_get_rule(kSecClass),
                    CFString::wrap_under_get_rule(kSecClassGenericPassword).into_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kSecAttrService),
                    CFString::from(self.service).into_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kSecAttrAccount),
                    CFString::from(account).into_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kSecAttrSynchronizable),
                    CFBoolean::false_value().into_CFType(),
                ),
                (
                    CFString::wrap_under_get_rule(kSecUseDataProtectionKeychain),
                    CFBoolean::true_value().into_CFType(),
                ),
            ]
        };
        let query = CFDictionary::from_CFType_pairs(&query_pairs);
        let mut pairs = query_pairs;
        pairs.extend(attributes.clone());
        let add = CFDictionary::from_CFType_pairs(&pairs);
        let update = CFDictionary::from_CFType_pairs(&attributes);
        let status = unsafe { SecItemAdd(add.as_concrete_TypeRef(), std::ptr::null_mut()) };
        let status = if status == errSecDuplicateItem {
            unsafe { SecItemUpdate(query.as_concrete_TypeRef(), update.as_concrete_TypeRef()) }
        } else {
            status
        };
        if status == 0 {
            Ok(())
        } else {
            Err(error(status))
        }
    }
    fn delete(&mut self, account: &str) -> Result<(), StoreError> {
        passwords::delete_generic_password_options(self.options(account))
            .map_err(|err| error(err.code()))
    }
}
