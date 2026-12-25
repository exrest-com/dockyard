//! Zmiana domyślnego urządzenia dźwięku. Windows nie ma na to publicznego API; wszystkie
//! przełączniki dźwięku używają tego interfejsu, niezmienionego od Windows 7.

use windows::{
    core::{IUnknown, IUnknown_Vtbl, Result, GUID, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Media::Audio::ERole,
        System::Com::{CoCreateInstance, CLSCTX_ALL},
    },
};
use windows_core::interface;

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Metody bez parametrów tylko trzymają miejsce w tablicy i nie wolno ich wywoływać.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn mix_format(&self) -> HRESULT;
    unsafe fn device_format(&self) -> HRESULT;
    unsafe fn reset_device_format(&self) -> HRESULT;
    unsafe fn set_device_format(&self) -> HRESULT;
    unsafe fn processing_period(&self) -> HRESULT;
    unsafe fn set_processing_period(&self) -> HRESULT;
    unsafe fn share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn property_value(&self) -> HRESULT;
    unsafe fn set_property_value(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

pub fn set_default(id: &str, roles: &[ERole]) -> Result<()> {
    let id = HSTRING::from(id);
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        roles.iter().try_for_each(|role| policy.set_default_endpoint(PCWSTR(id.as_ptr()), *role).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{Foundation::ERROR_NOT_FOUND, Media::Audio::eMultimedia};

    /// Nieistniejące urządzenie: potwierdza, że wołamy właściwą metodę, a niczego nie zmienia.
    #[test]
    #[ignore]
    fn reaches_the_right_method() {
        let _com = crate::Com::new();
        let nobody = "{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}";
        let error = set_default(nobody, &[eMultimedia]).unwrap_err();
        assert_eq!(error.code(), ERROR_NOT_FOUND.to_hresult());
    }
}
