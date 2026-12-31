//! Czytnik ekranu i inne programy, które oglądają okna przez UI Automation. Drzewo powstaje z ról widoku dopiero wtedy, gdy ktoś o nie
//! pyta, i żyje do następnej klatki. Pytania z innych programów COM przenosi do wątku okien, a prośby o kliknięcie czy wpisanie
//! tekstu trafiają do tej samej kolejki co zdarzenia, więc pytający na nic nie czeka.
#![allow(non_upper_case_globals)] // nazwy z Windows w dopasowaniach

use crate::{
    host::{deed, visit},
    node::{self, Role},
    stage::{Deed, Item},
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};
use windows::{
    core::{implement, Error, IUnknown, Interface, Result, BOOL, BSTR, HRESULT, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{ClientToScreen, ScreenToClient},
        System::{
            Com::SAFEARRAY,
            Ole::{SafeArrayCreateVector, SafeArrayPutElement},
            Variant::{VARIANT, VT_I4},
        },
        UI::Accessibility::*,
    },
};

thread_local! {
    /// Okna, o które ktoś już pytał. Pozostałe nie robią dla czytnika nic, nawet nie sprawdzają, czy jest.
    static ASKED: RefCell<HashSet<isize>> = RefCell::default();
}

/// Odpowiedź na `WM_GETOBJECT`; `None`, gdy pytanie nie jest do nas.
pub fn answer(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    ASKED.with_borrow_mut(|asked| asked.insert(hwnd.0 as isize));
    let root: IRawElementProviderSimple = Root { hwnd }.into();
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) })
}

/// Czy warto mówić o zmianach w tym oknie.
pub fn listened(hwnd: HWND) -> bool {
    ASKED.with_borrow(|asked| asked.contains(&(hwnd.0 as isize))) && unsafe { UiaClientsAreListening() }.as_bool()
}

/// Okno znika: Windows zapomina, co o nim wiedział.
pub fn gone(hwnd: HWND) {
    if ASKED.with_borrow_mut(|asked| asked.remove(&(hwnd.0 as isize))) {
        unsafe { UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None) };
    }
}

/* ---- zmiany ---- */

/// To, co czytnik już wie o oknie.
pub struct Told {
    items: Vec<Item>,
    focus: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum News {
    /// Inne elementy niż przedtem.
    Shape,
    Focus(u64),
    Switch(u64, bool),
    Chosen(u64, bool),
    Value(u64, String, String),
    Number(u64, f32, f32),
}

impl Told {
    pub fn new(items: Vec<Item>, focus: Option<u64>) -> Self {
        Told { items, focus }
    }

    /// Co się zmieniło od poprzedniej klatki.
    pub fn since(&self, old: Option<&Told>) -> Vec<News> {
        let mut news = Vec::new();
        if let Some(old) = old {
            if self.items.iter().map(|item| item.key).ne(old.items.iter().map(|item| item.key)) {
                news.push(News::Shape);
            } else {
                news.extend(self.items.iter().zip(&old.items).filter_map(|(new, old)| match (new.role, old.role) {
                    (Role::Switch(now), Role::Switch(was)) if now != was => Some(News::Switch(new.key, now)),
                    (Role::Tab(now), Role::Tab(was)) | (Role::Item(now), Role::Item(was)) if now != was => Some(News::Chosen(new.key, now)),
                    (Role::Input, _) if new.value != old.value => Some(News::Value(new.key, old.value.clone().unwrap_or_default(), new.value.clone().unwrap_or_default())),
                    (Role::Slider, _) => match (new.range, old.range) {
                        (Some(now), Some(was)) if now.now != was.now => Some(News::Number(new.key, was.now, now.now)),
                        _ => None,
                    },
                    _ => None,
                }));
            }
        }
        news.extend(self.focus.filter(|focus| old.is_none_or(|old| old.focus != Some(*focus))).map(News::Focus));
        news
    }
}

/// Mówi o zmianach. Czytnik od razu pyta o szczegóły, więc nie wolno wtedy trzymać okien.
pub fn tell(hwnd: HWND, news: Vec<News>) {
    let piece = |key: u64| IRawElementProviderSimple::from(Piece { hwnd, key });
    let changed = |key: u64, what: UIA_PROPERTY_ID, was: VARIANT, now: VARIANT| unsafe { UiaRaiseAutomationPropertyChangedEvent(&piece(key), what, &was, &now) };
    for one in news {
        let _ = match one {
            News::Shape => {
                let root: IRawElementProviderSimple = Root { hwnd }.into();
                unsafe { UiaRaiseStructureChangedEvent(&root, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0) }
            }
            News::Focus(key) => unsafe { UiaRaiseAutomationEvent(&piece(key), UIA_AutomationFocusChangedEventId) },
            News::Switch(key, now) => changed(key, UIA_ToggleToggleStatePropertyId, toggle(!now).0.into(), toggle(now).0.into()),
            News::Chosen(key, now) => changed(key, UIA_SelectionItemIsSelectedPropertyId, (!now).into(), now.into()),
            News::Value(key, was, now) => changed(key, UIA_ValueValuePropertyId, was.as_str().into(), now.as_str().into()),
            News::Number(key, was, now) => changed(key, UIA_RangeValueValuePropertyId, (was as f64).into(), (now as f64).into()),
        };
    }
}

/* ---- drzewo ---- */

/// Okno.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, Agile = false)]
struct Root {
    hwnd: HWND,
}

/// Element okna. Sam nic nie pamięta: za każdym razem znajduje się po kluczu.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, IValueProvider, IRangeValueProvider, ISelectionItemProvider, Agile = false)]
struct Piece {
    hwnd: HWND,
    key: u64,
}

fn fail(code: u32) -> Error {
    Error::from_hresult(HRESULT(code as i32))
}

/// Pusta odpowiedź, która nie jest błędem.
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn options() -> ProviderOptions {
    // Windows ma wołać nas w wątku okien, a nie w swoim.
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0)
}

fn toggle(on: bool) -> ToggleState {
    if on { ToggleState_On } else { ToggleState_Off }
}

fn items(hwnd: HWND) -> Result<(Rc<Vec<Item>>, f32)> {
    visit(|host| host.items(hwnd)).ok_or_else(|| fail(UIA_E_TIMEOUT))?.ok_or_else(|| fail(UIA_E_ELEMENTNOTAVAILABLE))
}

/// Pierwsze albo ostatnie dziecko.
fn child(hwnd: HWND, items: &[Item], up: Option<usize>, last: bool) -> Result<IRawElementProviderFragment> {
    let mut kids = items.iter().filter(|item| item.up == up);
    let found = if last { kids.next_back() } else { kids.next() };
    found.map_or_else(none, |item| Ok(Piece { hwnd, key: item.key }.into()))
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    /// Nazwę i rodzaj okna Windows zna sam.
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.hwnd) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, way: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match way {
            NavigateDirection_FirstChild | NavigateDirection_LastChild => child(self.hwnd, &items(self.hwnd)?.0, None, way == NavigateDirection_LastChild),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd }.into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut p = POINT { x: x as i32, y: y as i32 };
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        let key = visit(|host| host.key_at(self.hwnd, p.x, p.y)).ok_or_else(|| fail(UIA_E_TIMEOUT))?;
        Ok(key.map_or_else(|| Root { hwnd: self.hwnd }.into(), |key| Piece { hwnd: self.hwnd, key }.into()))
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let key = visit(|host| host.focus_key(self.hwnd)).ok_or_else(|| fail(UIA_E_TIMEOUT))?;
        key.map_or_else(none, |key| Ok(Piece { hwnd: self.hwnd, key }.into()))
    }
}

/// Czego można użyć w elemencie.
fn offers(item: &Item, pattern: UIA_PATTERN_ID) -> bool {
    let number = matches!(item.role, Role::Slider | Role::Meter);
    match pattern {
        UIA_InvokePatternId => item.press && !matches!(item.role, Role::Switch(_) | Role::Tab(_)),
        UIA_TogglePatternId => matches!(item.role, Role::Switch(_)),
        UIA_SelectionItemPatternId => matches!(item.role, Role::Tab(_) | Role::Item(_)),
        UIA_RangeValuePatternId => number && item.range.is_some(),
        UIA_ValuePatternId => item.role == Role::Input || number && item.range.is_none() && item.value.is_some(),
        _ => false,
    }
}

impl Piece {
    fn see<R>(&self, look: impl FnOnce(&Item) -> R) -> Result<R> {
        let (items, _) = items(self.hwnd)?;
        items.iter().find(|item| item.key == self.key).map(look).ok_or_else(|| fail(UIA_E_ELEMENTNOTAVAILABLE))
    }
    fn range(&self) -> Result<node::Range> {
        self.see(|item| item.range)?.ok_or_else(|| fail(UIA_E_NOTSUPPORTED))
    }
    /// Zleca, o ile element to umie.
    fn ask(&self, can: impl FnOnce(&Item) -> bool, what: Deed) -> Result<()> {
        if !self.see(can)? {
            return Err(fail(UIA_E_INVALIDOPERATION));
        }
        deed(self.hwnd, self.key, what);
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for Piece_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(options())
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if !self.see(|item| offers(item, pattern))? {
            return none();
        }
        let piece = Piece { hwnd: self.hwnd, key: self.key };
        match pattern {
            UIA_InvokePatternId => IInvokeProvider::from(piece).cast(),
            UIA_TogglePatternId => IToggleProvider::from(piece).cast(),
            UIA_SelectionItemPatternId => ISelectionItemProvider::from(piece).cast(),
            UIA_RangeValuePatternId => IRangeValueProvider::from(piece).cast(),
            _ => IValueProvider::from(piece).cast(),
        }
    }
    fn GetPropertyValue(&self, what: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let focused = || visit(|host| host.focus_key(self.hwnd)).flatten() == Some(self.key);
        self.see(|item| match what {
            UIA_ControlTypePropertyId => match item.role {
                Role::Slider => UIA_SliderControlTypeId,
                Role::Tab(_) => UIA_TabItemControlTypeId,
                Role::Item(_) => UIA_ListItemControlTypeId,
                Role::Link => UIA_HyperlinkControlTypeId,
                Role::Image => UIA_ImageControlTypeId,
                Role::Heading | Role::Text => UIA_TextControlTypeId,
                Role::Input => UIA_EditControlTypeId,
                Role::Meter => UIA_ProgressBarControlTypeId,
                // Przełącznik to przycisk, który ma stan, tak jak w przeglądarce.
                _ => UIA_ButtonControlTypeId,
            }.0.into(),
            UIA_NamePropertyId => item.name.as_str().into(),
            UIA_HelpTextPropertyId => item.help.as_deref().map_or_else(VARIANT::default, Into::into),
            // Przycisk nie ma wartości, więc na przykład godzina w kalendarzu jest jego stanem.
            UIA_ItemStatusPropertyId if !offers(item, UIA_ValuePatternId) => item.value.as_deref().map_or_else(VARIANT::default, Into::into),
            UIA_HeadingLevelPropertyId if item.role == Role::Heading => HeadingLevel1.0.into(),
            UIA_IsKeyboardFocusablePropertyId => item.reach.into(),
            UIA_HasKeyboardFocusPropertyId => (item.reach && focused()).into(),
            UIA_IsPasswordPropertyId => item.secret.into(),
            UIA_IsOffscreenPropertyId => item.seen.is_empty().into(),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Piece_Impl {
    fn Navigate(&self, way: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (items, _) = items(self.hwnd)?;
        let at = items.iter().position(|item| item.key == self.key).ok_or_else(|| fail(UIA_E_ELEMENTNOTAVAILABLE))?;
        let up = items[at].up;
        let same = |item: &&Item| item.up == up;
        let near = match way {
            NavigateDirection_FirstChild | NavigateDirection_LastChild => return child(self.hwnd, &items, Some(at), way == NavigateDirection_LastChild),
            NavigateDirection_Parent => match up {
                Some(up) => Some(&items[up]),
                None => return Ok(Root { hwnd: self.hwnd }.into()),
            },
            NavigateDirection_NextSibling => items[at + 1..].iter().find(same),
            NavigateDirection_PreviousSibling => items[..at].iter().rev().find(same),
            _ => None,
        };
        near.map_or_else(none, |item| Ok(Piece { hwnd: self.hwnd, key: item.key }.into()))
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let list = SafeArrayCreateVector(VT_I4, 0, 3);
            for (at, part) in [UiaAppendRuntimeId as i32, (self.key >> 32) as i32, self.key as i32].iter().enumerate() {
                SafeArrayPutElement(list, &(at as i32), part as *const i32 as _)?;
            }
            Ok(list)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (items, scale) = items(self.hwnd)?;
        let r = items.iter().find(|item| item.key == self.key).ok_or_else(|| fail(UIA_E_ELEMENTNOTAVAILABLE))?.place;
        let mut corner = POINT::default();
        let _ = unsafe { ClientToScreen(self.hwnd, &mut corner) };
        let px = |v: f32| (v * scale) as f64;
        Ok(UiaRect { left: corner.x as f64 + px(r.x), top: corner.y as f64 + px(r.y), width: px(r.w), height: px(r.h) })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.ask(|item| item.reach, Deed::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd }.into())
    }
}

impl IInvokeProvider_Impl for Piece_Impl {
    fn Invoke(&self) -> Result<()> {
        self.ask(|item| item.press, Deed::Press)
    }
}

impl IToggleProvider_Impl for Piece_Impl {
    fn Toggle(&self) -> Result<()> {
        self.ask(|item| item.press, Deed::Press)
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        self.see(|item| toggle(item.role == Role::Switch(true)))
    }
}

impl ISelectionItemProvider_Impl for Piece_Impl {
    fn Select(&self) -> Result<()> {
        self.ask(|item| item.press, Deed::Press)
    }
    /// Wybrać można tylko jedno naraz.
    fn AddToSelection(&self) -> Result<()> {
        Err(fail(UIA_E_INVALIDOPERATION))
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(fail(UIA_E_INVALIDOPERATION))
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.see(|item| matches!(item.role, Role::Tab(true) | Role::Item(true)).into())
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IValueProvider_Impl for Piece_Impl {
    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        let words = if value.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { value.as_wide() }) };
        self.ask(|item| item.write, Deed::Write(words))
    }
    /// Tajna treść nie wychodzi z okna także wtedy, gdy ktoś o nią wprost pyta.
    fn Value(&self) -> Result<BSTR> {
        self.see(|item| BSTR::from(item.value.as_deref().unwrap_or("")))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        self.see(|item| (!item.write).into())
    }
}

impl IRangeValueProvider_Impl for Piece_Impl {
    fn SetValue(&self, value: f64) -> Result<()> {
        let range = self.range()?;
        if !(range.min as f64..=range.max as f64).contains(&value) {
            return Err(Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG));
        }
        self.ask(|item| item.slide, Deed::Slide(value as f32))
    }
    fn Value(&self) -> Result<f64> {
        Ok(self.range()?.now as f64)
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        self.see(|item| (!item.slide).into())
    }
    fn Maximum(&self) -> Result<f64> {
        Ok(self.range()?.max as f64)
    }
    fn Minimum(&self) -> Result<f64> {
        Ok(self.range()?.min as f64)
    }
    fn LargeChange(&self) -> Result<f64> {
        self.range().map(|range| (range.max - range.min) as f64 / 10.0)
    }
    fn SmallChange(&self) -> Result<f64> {
        self.range().map(|range| (range.max - range.min) as f64 / 100.0)
    }
}
