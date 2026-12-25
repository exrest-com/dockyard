//! Odczyt drzewa UI Automation. Całe drzewo przychodzi jednym wywołaniem międzyprocesowym,
//! a potem czytamy je już tylko z pamięci.
#![allow(non_upper_case_globals)] // stałe UIA użyte we wzorcach

use crate::{
    risk,
    view::{is_control, Node},
    window,
};
use windows::{
    core::{Interface, Result, BSTR},
    Win32::{
        Foundation::{HWND, POINT},
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            Variant::VARIANT,
        },
        UI::{Accessibility::*, WindowsAndMessaging::WindowFromPoint},
    },
};

/// Właściwości potrzebne do pokazania elementu.
const SHOWN: [UIA_PROPERTY_ID; 23] = [
    UIA_ProcessIdPropertyId,
    UIA_NativeWindowHandlePropertyId,
    UIA_NamePropertyId,
    UIA_ControlTypePropertyId,
    UIA_BoundingRectanglePropertyId,
    UIA_IsEnabledPropertyId,
    UIA_IsOffscreenPropertyId,
    UIA_IsPasswordPropertyId,
    UIA_HasKeyboardFocusPropertyId,
    UIA_HelpTextPropertyId,
    UIA_AutomationIdPropertyId,
    UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId,
    UIA_ToggleToggleStatePropertyId,
    UIA_ValueValuePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_RangeValueValuePropertyId,
    UIA_SelectionItemIsSelectedPropertyId,
    UIA_ExpandCollapseExpandCollapseStatePropertyId,
    UIA_ScrollVerticallyScrollablePropertyId,
    UIA_ScrollVerticalScrollPercentPropertyId,
];

pub struct Reader {
    pub uia: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    /// Całe drzewo tego, co widać.
    screen: IUIAutomationCacheRequest,
    /// Całe drzewo razem z tym, co poza ekranem.
    everything: IUIAutomationCacheRequest,
    /// Tylko jeden element.
    single: IUIAutomationCacheRequest,
}

/// Drzewo okna i elementy, do których odnoszą się numery `source`.
pub struct Tree {
    pub root: Node,
    pub elements: Vec<IUIAutomationElement>,
}

impl Tree {
    /// Czy drzewo obejmuje już to okno. Dialogi bywają w drzewie swojego właściciela, menu już nie.
    pub fn contains_window(&self, hwnd: HWND) -> bool {
        let handle = |e: &IUIAutomationElement| unsafe { e.CachedNativeWindowHandle() }.unwrap_or_default();
        self.elements.iter().any(|e| handle(e) == hwnd)
    }

    /// Dokłada menu albo dialog na początek, bo leży na wierzchu i to nim trzeba się teraz zająć.
    pub fn put_on_top(&mut self, mut popup: Tree) {
        fn shift(node: &mut Node, by: usize) {
            node.source += by;
            node.children.iter_mut().for_each(|child| shift(child, by));
        }
        shift(&mut popup.root, self.elements.len());
        self.elements.append(&mut popup.elements);
        self.root.children.insert(0, popup.root);
    }
}

impl Reader {
    pub fn new() -> Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            if let Ok(newer) = uia.cast::<IUIAutomation2>() {
                // Zawieszony program nie może zatrzymać silnika na domyślne 20 s.
                let _ = newer.SetConnectionTimeout(2_000);
                let _ = newer.SetTransactionTimeout(8_000);
            }
            let request = |scope: TreeScope, filter: &IUIAutomationCondition| -> Result<IUIAutomationCacheRequest> {
                let request = uia.CreateCacheRequest()?;
                for property in SHOWN {
                    request.AddProperty(property)?;
                }
                request.SetTreeScope(scope)?;
                request.SetTreeFilter(filter)?;
                Ok(request)
            };
            let control = uia.ControlViewCondition()?;
            let on_screen = uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
            let shown = uia.CreateAndCondition(&control, &on_screen)?;
            Ok(Reader {
                walker: uia.ControlViewWalker()?,
                screen: request(TreeScope_Subtree, &shown)?,
                everything: request(TreeScope_Subtree, &control)?,
                single: request(TreeScope_Element, &uia.RawViewCondition()?)?,
                uia,
            })
        }
    }

    pub fn window(&self, hwnd: HWND, all: bool) -> Result<Tree> {
        let read = |request| unsafe { self.uia.ElementFromHandleBuildCache(hwnd, request) }.map(|top| tree(&top));
        if all || window::is_minimized(hwnd) {
            return read(&self.everything);
        }
        let shown = read(&self.screen)?;
        let chromium = window::class_name(hwnd).starts_with("Chrome_WidgetWin");
        if has_doc(&shown.root) || !(chromium || shown.elements.len() < 12) {
            return Ok(shown);
        }
        // Chromium oznacza zasłoniętą stronę jako „poza ekranem”, choć normalnie da się nią sterować.
        let mut whole = read(&self.everything)?;
        uncover(&mut whole.root);
        Ok(whole)
    }

    pub fn inside(&self, element: &IUIAutomationElement, all: bool) -> Result<Tree> {
        let request = if all { &self.everything } else { &self.screen };
        Ok(tree(&unsafe { element.BuildUpdatedCache(request) }?))
    }

    /// Aktualny stan elementu; błąd oznacza, że już go nie ma.
    pub fn refresh(&self, element: &IUIAutomationElement) -> Result<(IUIAutomationElement, Node)> {
        let fresh = unsafe { element.BuildUpdatedCache(&self.single) }?;
        let node = node(&fresh, 0);
        Ok((fresh, node))
    }

    /// Element klasycznej kontrolki.
    pub fn control(&self, hwnd: HWND) -> Option<(IUIAutomationElement, Node)> {
        let element = unsafe { self.uia.ElementFromHandleBuildCache(hwnd, &self.single) }.ok()?;
        let node = node(&element, 0);
        Some((element, node))
    }

    pub fn focused(&self) -> Option<(IUIAutomationElement, Node)> {
        let element = unsafe { self.uia.GetFocusedElementBuildCache(&self.single) }.ok()?;
        let node = node(&element, 0);
        Some((element, node))
    }

    pub fn at_point(&self, x: i32, y: i32) -> Option<(IUIAutomationElement, Node)> {
        let element = unsafe { self.uia.ElementFromPointBuildCache(POINT { x, y }, &self.single) }.ok()?;
        let process = unsafe { element.CachedProcessId() }.unwrap_or_default() as u32;
        let below = window::root(unsafe { WindowFromPoint(POINT { x, y }) });
        // UI Automation widzi też okna Dockyard przezroczyste dla myszy, np. poświatę u góry ekranu i krąg
        // w miejscu kliknięcia. Ich wnętrze rysuje osobny proces WebView2.
        if process != window::pid(below) && window::is_own_process(process) && !window::is_own(below) {
            return self.window_at_point(below, x, y);
        }
        let node = node(&element, 0);
        Some((element, node))
    }

    /// Element okna pod punktem, gdy samo pytanie o punkt trafia w coś innego.
    pub fn window_at_point(&self, hwnd: HWND, x: i32, y: i32) -> Option<(IUIAutomationElement, Node)> {
        let tree = self.window(hwnd, false).ok()?;
        self.refresh(&tree.elements[under_point(&tree.root, x, y).source]).ok()
    }

    pub fn parent(&self, element: &IUIAutomationElement) -> Option<(IUIAutomationElement, Node)> {
        let parent = unsafe { self.walker.GetParentElementBuildCache(element, &self.single) }.ok()?;
        let node = node(&parent, 0);
        Some((parent, node))
    }

    /// Jak `parent`, ale `None` znaczy, że wyżej nic już nie ma, a błąd, że nie dało się tego odczytać.
    pub fn above(&self, element: &IUIAutomationElement) -> Result<Option<(IUIAutomationElement, Node)>> {
        match unsafe { self.walker.GetParentElementBuildCache(element, &self.single) } {
            Ok(parent) => {
                let node = node(&parent, 0);
                Ok(Some((parent, node)))
            }
            // Pusty wskaźnik: szczyt drzewa albo element, którego już nie ma.
            Err(error) if error.code().is_ok() => self.refresh(element).map(|_| None),
            Err(error) => Err(error),
        }
    }

    pub fn same(&self, a: &IUIAutomationElement, b: &IUIAutomationElement) -> bool {
        unsafe { self.uia.CompareElements(a, b) }.is_ok_and(|same| same.as_bool())
    }

    /// Czy `inner` leży w drzewie pod `outer` (albo jest nim samym).
    pub fn within(&self, inner: &IUIAutomationElement, outer: &IUIAutomationElement) -> bool {
        let mut at = Some(inner.clone());
        for _ in 0..30 {
            let Some(element) = at else { return false };
            if self.same(&element, outer) {
                return true;
            }
            at = self.parent(&element).map(|(parent, _)| parent);
        }
        false
    }
}

/// Element pod punktem. Puste kontenery, np. przezroczysta warstwa na całą stronę, nie zasłaniają tego,
/// co leży głębiej, więc najpierw szukamy czegoś z treścią, a dopiero potem najmniejszego kontenera.
fn under_point(root: &Node, x: i32, y: i32) -> &Node {
    let covers = |n: &Node| n.rect[0] <= x && x < n.rect[2] && n.rect[1] <= y && y < n.rect[3] && !n.offscreen;
    fn meaningful<'a>(node: &'a Node, covers: &impl Fn(&Node) -> bool) -> Option<&'a Node> {
        let inner = node.children.iter().rev().find_map(|child| meaningful(child, covers));
        let content = is_control(node.role) || node.action || (matches!(node.role, "text" | "image") && !node.name.is_empty());
        inner.or_else(|| (content && covers(node)).then_some(node))
    }
    fn smallest<'a>(node: &'a Node, best: &mut (i64, &'a Node), covers: &impl Fn(&Node) -> bool) {
        let [l, t, r, b] = node.rect.map(i64::from);
        if covers(node) && (r - l).saturating_mul(b - t) <= best.0 {
            *best = ((r - l).saturating_mul(b - t), node);
        }
        node.children.iter().for_each(|child| smallest(child, best, covers));
    }
    meaningful(root, &covers).unwrap_or_else(|| {
        let mut best = (i64::MAX, root);
        smallest(root, &mut best, &covers);
        best.1
    })
}

/// Czy drzewo wygląda na jeszcze niezbudowane. Chromium zaczyna je tworzyć dopiero po pierwszym
/// pytaniu, więc na początku widać samą ramkę z pustym dokumentem.
pub fn is_unready(tree: &Tree, hwnd: HWND) -> bool {
    if window::is_minimized(hwnd) {
        return false;
    }
    // Pojedyncza pusta ramka na gotowej stronie jest normalna, więc liczy się, czy puste są wszystkie.
    fn docs(node: &Node) -> (usize, usize) {
        let own = node.role == "doc" && node.value.as_ref().is_none_or(|v| v.contains(':'));
        let start = (own as usize, (own && !node.children.is_empty()) as usize);
        node.children.iter().map(docs).fold(start, |sum, inner| (sum.0 + inner.0, sum.1 + inner.1))
    }
    let (all, filled) = docs(&tree.root);
    let chromium = window::class_name(hwnd).starts_with("Chrome_WidgetWin");
    (chromium && tree.elements.len() < 12) || (all > 0 && filled == 0)
}

fn has_doc(node: &Node) -> bool {
    node.role == "doc" || node.children.iter().any(has_doc)
}

/// Zdejmuje „poza ekranem” ze strony i jej wnętrza; o widoczności rozstrzygnie położenie.
fn uncover(node: &mut Node) {
    fn clear(node: &mut Node) {
        node.offscreen = false;
        node.children.iter_mut().for_each(clear);
    }
    if node.role == "doc" { clear(node) } else { node.children.iter_mut().for_each(uncover) }
}

fn tree(top: &IUIAutomationElement) -> Tree {
    let mut elements = Vec::new();
    let root = branch(top, 0, &mut elements);
    Tree { root, elements }
}

/// Drzewo układa cudzy program albo strona, więc głębokość musi mieć granicę: przepełnienie stosu
/// zamknęłoby cały Dockyard.
const DEEPEST: usize = 1_000;

fn branch(element: &IUIAutomationElement, depth: usize, elements: &mut Vec<IUIAutomationElement>) -> Node {
    let mut node = node(element, elements.len());
    elements.push(element.clone());
    // Wnętrze odsłoniętego hasła to jego treść jako zwykły napis.
    if depth >= DEEPEST || node.password {
        return node;
    }
    unsafe {
        // Brak dzieci to pusty wskaźnik, czyli dla nas błąd.
        if let Ok(children) = element.GetCachedChildren() {
            let count = children.Length().unwrap_or(0);
            node.children = (0..count)
                .filter_map(|i| children.GetElement(i).ok())
                // Nasze okno osadzone w cudzym też jest dla agenta niedostępne.
                .filter(|child| child.CachedProcessId().is_ok_and(|pid| pid as u32 != std::process::id()))
                .map(|child| branch(&child, depth + 1, elements))
                .collect();
        }
    }
    node
}

fn node(element: &IUIAutomationElement, source: usize) -> Node {
    let get = |id| unsafe { element.GetCachedPropertyValue(id) }.unwrap_or_default();
    let text = |id| BSTR::try_from(&get(id)).map(|s| s.to_string()).unwrap_or_default();
    let yes = |id| bool::try_from(&get(id)).unwrap_or(false);
    let int = |id| i32::try_from(&get(id)).unwrap_or(-1);
    let float = |id| f64::try_from(&get(id)).ok();

    let role = role(int(UIA_ControlTypePropertyId));
    let name = text(UIA_NamePropertyId);
    let hint = if name.trim().is_empty() {
        Some(text(UIA_HelpTextPropertyId)).filter(|h| !h.is_empty()).unwrap_or_else(|| text(UIA_AutomationIdPropertyId))
    } else {
        String::new()
    };
    let named = || risk::is_password_name(if hint.is_empty() { &name } else { &hint });
    let password = yes(UIA_IsPasswordPropertyId) || (matches!(role, "edit" | "combo") && named());
    let has_value = yes(UIA_IsValuePatternAvailablePropertyId);
    let range = yes(UIA_IsRangeValuePatternAvailablePropertyId);
    // Wartości pola hasła nie wyjmujemy nawet z pamięci podręcznej. Adres linku jest długi i zbędny.
    let value = if password || role == "link" {
        None
    } else if has_value {
        Some(text(UIA_ValueValuePropertyId))
    } else if range {
        float(UIA_RangeValueValuePropertyId).map(|v| format!("{}", (v * 100.0).round() / 100.0))
    } else {
        None
    };
    let rect = unsafe { element.CachedBoundingRectangle() }.unwrap_or_default();
    Node {
        role,
        name,
        value,
        hint,
        rect: [rect.left, rect.top, rect.right, rect.bottom],
        disabled: !yes(UIA_IsEnabledPropertyId),
        focused: yes(UIA_HasKeyboardFocusPropertyId),
        offscreen: yes(UIA_IsOffscreenPropertyId),
        password,
        readonly: has_value && yes(UIA_ValueIsReadOnlyPropertyId),
        action: yes(UIA_IsInvokePatternAvailablePropertyId),
        checked: yes(UIA_IsTogglePatternAvailablePropertyId)
            .then(|| int(UIA_ToggleToggleStatePropertyId) == ToggleState_On.0),
        selected: yes(UIA_SelectionItemIsSelectedPropertyId),
        expanded: match ExpandCollapseState(int(UIA_ExpandCollapseExpandCollapseStatePropertyId)) {
            ExpandCollapseState_Expanded | ExpandCollapseState_PartiallyExpanded => Some(true),
            ExpandCollapseState_Collapsed => Some(false),
            _ => None,
        },
        scroll: yes(UIA_ScrollVerticallyScrollablePropertyId)
            .then(|| float(UIA_ScrollVerticalScrollPercentPropertyId).unwrap_or(0.0).max(0.0)),
        children: Vec::new(),
        source,
    }
}

fn role(control_type: i32) -> &'static str {
    match UIA_CONTROLTYPE_ID(control_type) {
        UIA_ButtonControlTypeId => "button",
        UIA_CalendarControlTypeId => "calendar",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_ComboBoxControlTypeId => "combo",
        UIA_EditControlTypeId => "edit",
        UIA_HyperlinkControlTypeId => "link",
        UIA_ImageControlTypeId => "image",
        UIA_ListItemControlTypeId => "item",
        UIA_ListControlTypeId => "list",
        UIA_MenuControlTypeId => "menu",
        UIA_MenuBarControlTypeId => "menubar",
        UIA_MenuItemControlTypeId => "menuitem",
        UIA_ProgressBarControlTypeId => "progress",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_ScrollBarControlTypeId => "scrollbar",
        UIA_SliderControlTypeId => "slider",
        UIA_SpinnerControlTypeId => "spinner",
        UIA_StatusBarControlTypeId => "statusbar",
        UIA_TabControlTypeId => "tabs",
        UIA_TabItemControlTypeId => "tab",
        UIA_TextControlTypeId => "text",
        UIA_ToolBarControlTypeId => "toolbar",
        UIA_ToolTipControlTypeId => "tooltip",
        UIA_TreeControlTypeId => "tree",
        UIA_TreeItemControlTypeId => "treeitem",
        UIA_ThumbControlTypeId => "thumb",
        UIA_DataGridControlTypeId | UIA_TableControlTypeId => "table",
        UIA_DataItemControlTypeId => "row",
        UIA_DocumentControlTypeId => "doc",
        UIA_SplitButtonControlTypeId => "splitbutton",
        UIA_WindowControlTypeId => "window",
        UIA_PaneControlTypeId => "pane",
        UIA_HeaderControlTypeId => "header",
        UIA_HeaderItemControlTypeId => "headeritem",
        UIA_TitleBarControlTypeId => "titlebar",
        UIA_SeparatorControlTypeId => "separator",
        _ => "group",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(role: &'static str, name: &str, rect: [i32; 4], children: Vec<Node>) -> Node {
        Node { role, name: name.into(), rect, children, ..Default::default() }
    }

    #[test]
    fn empty_layers_do_not_hide_what_is_below() {
        let button = at("button", "Usuń", [10, 10, 60, 30], vec![at("text", "Usuń", [12, 12, 50, 28], vec![])]);
        let page = at("group", "", [0, 0, 500, 500], vec![at("group", "", [0, 0, 100, 100], vec![button])]);
        let layer = at("group", "", [0, 0, 500, 500], vec![at("pane", "", [0, 0, 500, 200], vec![])]);
        let window = at("window", "Okno", [0, 0, 500, 500], vec![page, layer]);
        assert_eq!(under_point(&window, 20, 20).name, "Usuń");
        assert_eq!(under_point(&window, 55, 20).role, "button");
        // Nic z treścią: najmniejszy kontener, a nie całe okno.
        assert_eq!(under_point(&window, 80, 80).rect, [0, 0, 100, 100]);
        assert_eq!(under_point(&window, 900, 900).role, "window");
    }
}
