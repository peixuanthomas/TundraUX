use crate::{Item, Kind};
use serde_json::Value;
use std::collections::HashMap;
use url::Url;

const MAX_ITEMS: usize = 4096;
const MAX_TEXT: usize = 512 * 1024;
const MAX_CONTROLS: usize = 256;

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(crate) fn clean(value: &str, limit: usize) -> String {
    value
        .chars()
        .take(limit)
        .filter(|ch| !ch.is_control())
        .collect()
}

pub(crate) fn destination(input: &str) -> Option<String> {
    if input.is_empty() || input == "about:blank" {
        return Some("about:blank".into());
    }
    let url = Url::parse(input).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

pub(crate) fn origin(input: &str) -> Option<String> {
    let url = Url::parse(input).ok()?;
    matches!(url.scheme(), "https" | "http").then(|| url.origin().ascii_serialization())
}

fn property<'a>(node: &'a Value, name: &str) -> &'a Value {
    node["properties"]
        .as_array()
        .and_then(|entries| entries.iter().find(|v| v["name"] == name))
        .map(|v| &v["value"]["value"])
        .unwrap_or(&Value::Null)
}

fn kind(node: &Value) -> Option<Kind> {
    let checked = || property(node, "checked") == "true" || property(node, "checked") == true;
    match text(&node["role"]["value"]) {
        "StaticText" | "ListMarker" => Some(Kind::Text),
        "heading" => Some(Kind::Heading),
        "image" => Some(Kind::Image),
        "link" => Some(Kind::Link),
        "button" | "toggleButton" | "disclosureTriangle" | "menuitem" | "tab" => Some(Kind::Button),
        "textbox" | "searchbox" | "spinbutton" => Some(Kind::Input),
        "checkbox" | "switch" => Some(Kind::Checkbox(checked())),
        "radio" => Some(Kind::Radio(checked())),
        "combobox" | "listbox" | "ComboBoxSelect" => Some(Kind::Select(Vec::new())),
        _ => None,
    }
}

pub(crate) struct TextPage {
    pub items: Vec<Item>,
    pub describe: Vec<usize>,
    pub truncated: bool,
    pub focused: Option<u64>,
    option_budget: usize,
}

impl TextPage {
    pub fn from_tree(tree: &Value, generation: u64) -> Self {
        let nodes = tree["nodes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut index: HashMap<_, _> = nodes.iter().map(|v| (text(&v["nodeId"]), v)).collect();
        let mut stack = Vec::new();
        if let Some(root) = nodes.first() {
            stack.push((text(&root["nodeId"]), false));
        }
        let mut page = Self {
            items: Vec::new(),
            describe: Vec::new(),
            truncated: false,
            focused: None,
            option_budget: MAX_TEXT,
        };
        let mut used = 0;
        while let Some((id, suppress_text)) = stack.pop() {
            if used >= MAX_TEXT || page.items.len() >= MAX_ITEMS {
                page.truncated = true;
                break;
            }
            let Some(node) = index.remove(id) else {
                continue;
            };
            let mut suppress = suppress_text;
            if node["ignored"] != true
                && let Some(kind) = kind(node)
                && !(suppress_text && matches!(kind, Kind::Text | Kind::Image))
            {
                let label = text(&node["name"]["value"]);
                let mut name = if kind == Kind::Text {
                    label
                        .chars()
                        .take(8192)
                        .filter(|&ch| ch == '\n' || ch == '\t' || !ch.is_control())
                        .collect::<String>()
                        .replace('\t', "    ")
                } else {
                    clean(label, 8192)
                };
                if name.is_empty() && matches!(kind, Kind::Input | Kind::Select(_)) {
                    name = clean(text(property(node, "placeholder")), 512);
                }
                let id = node["backendDOMNodeId"].as_u64().unwrap_or_default();
                let mut item = Item {
                    id: (generation << 32) | id,
                    text: name,
                    value: String::new(),
                    url: if kind == Kind::Link {
                        destination(text(property(node, "url")))
                            .filter(|s| s != "about:blank")
                            .unwrap_or_default()
                    } else {
                        String::new()
                    },
                    disabled: id == 0 || property(node, "disabled") == true,
                    kind,
                };
                if !item.text.is_empty() || item.interactive() {
                    let editable = matches!(item.kind, Kind::Input | Kind::Select(_));
                    if editable || item.kind == Kind::Button {
                        if page.describe.len() < MAX_CONTROLS {
                            page.describe.push(page.items.len());
                            if editable {
                                // CDP can provide a value for an unidentified field. Never publish
                                // it until the DOM confirms this field is not a password.
                                item.value = clean(text(&node["value"]["value"]), 4096);
                            }
                        } else if editable {
                            item.disabled = true;
                            page.truncated = true;
                        }
                    }
                    if property(node, "focused") == true {
                        page.focused = Some(item.id);
                    }
                    used += item.text.len() + item.url.len() + item.value.len();
                    page.items.push(item);
                    suppress = true;
                }
            }
            if let Some(children) = node["childIds"].as_array() {
                stack.extend(children.iter().rev().map(|child| (text(child), suppress)));
            }
        }
        page
    }

    pub fn describe(&mut self, index: usize, node: &Value) {
        let item = &mut self.items[index];
        describe(item, node);
        if let Kind::Select(options) = &mut item.kind {
            for (n, (label, value)) in options.iter().enumerate() {
                let size = label.len() + value.len() + std::mem::size_of::<(String, String)>();
                if size > self.option_budget {
                    options.truncate(n);
                    self.truncated = true;
                    break;
                }
                self.option_budget -= size;
            }
        }
    }
}

fn attr<'a>(node: &'a Value, key: &str) -> Option<&'a str> {
    node["attributes"]
        .as_array()?
        .chunks_exact(2)
        .find(|pair| pair[0] == key)?
        .get(1)?
        .as_str()
}

fn describe(item: &mut Item, node: &Value) {
    let field = text(&node["nodeName"]);
    let ty = attr(node, "type").unwrap_or_default();
    if field == "INPUT" && ty.eq_ignore_ascii_case("password") {
        item.kind = Kind::Password;
        item.value = "*".repeat(item.value.chars().count());
    } else if field == "INPUT" && ty.eq_ignore_ascii_case("file") {
        item.kind = Kind::File;
        item.value.clear();
    } else if field == "INPUT" && matches!(item.kind, Kind::Select(_)) {
        item.kind = Kind::Input;
    } else if field == "TEXTAREA" {
        item.kind = Kind::Textarea;
    } else if field == "SELECT" {
        let mut options = Vec::new();
        collect_options(node, &mut options);
        // Chromium's accessibility value is the displayed label, not the submitted value.
        if let Some((_, value)) = options.iter().find(|(label, _)| *label == item.value) {
            item.value.clone_from(value);
        }
        item.kind = Kind::Select(options);
    } else if field.is_empty() {
        item.value.clear();
        item.disabled = true;
    }
    if item.text.is_empty() {
        item.text = clean(
            attr(node, "placeholder")
                .or_else(|| attr(node, "name"))
                .unwrap_or_default(),
            512,
        );
    }
}

fn collect_options(node: &Value, options: &mut Vec<(String, String)>) {
    for child in node["children"].as_array().into_iter().flatten() {
        if options.len() >= 512 || attr(child, "disabled").is_some() {
            continue;
        }
        if child["nodeName"] == "OPTGROUP" {
            collect_options(child, options);
        } else if child["nodeName"] == "OPTION" {
            let label =
                attr(child, "label").unwrap_or_else(|| text(&child["children"][0]["nodeValue"]));
            let value = attr(child, "value").unwrap_or(label);
            options.push((clean(label, 256), clean(value, 1024)));
        }
    }
}

pub(crate) const OBSERVE: &str = r#"(() => {
    if (!globalThis.uxChanges) {
        const changed = () => globalThis.uxDirty = true;
        globalThis.uxChanges = new MutationObserver(changed);
        uxChanges.observe(document, { subtree: true, childList: true, characterData: true,
            attributes: true, attributeFilter: ['hidden','class','aria-hidden','aria-label','aria-checked',
                'aria-expanded','aria-selected','disabled','type','href','value','open'] });
        for (const e of ['input', 'change', 'focusin', 'focusout','selectionchange']) document.addEventListener(e, changed, true);
        changed();
    }
    const changes = uxDirty;
    uxDirty = false;
    const field = document.activeElement;
    const caret = field?.selectionStart == null ? null :
        Array.from(field.value.slice(0, Math.min(4096, field.selectionStart))).length;
    return {changes, caret, title:document.title.slice(0,1024)};
})()"#;

pub(crate) const ACTIVATE: &str = r#"function(value){
    if (!this.isConnected || this.disabled) return false;
    this.scrollIntoView({block: 'nearest', inline: 'nearest'});
    this.focus({preventScroll: true});
    if (value === null) { this.click(); return true; }
    if (this.readOnly || this.type === 'file') return false;
    if (this.matches('select') && !Array.from(this.options).some(
        option => option.value === value && !option.matches(':disabled'))) return false;
    if (this.isContentEditable) {
        this.textContent = value;
    } else if (this.matches('input,textarea,select')) {
        this.value = value;
    } else return false;
    this.dispatchEvent(new Event('input', {bubbles:true}));
    this.dispatchEvent(new Event('change', {bubbles:true}));
    return true;
}"#;

// Verify and insert in the same isolated-world turn. A page may move focus in a click handler.
pub(crate) const EDIT: &str = r#"function(action, text){
    if (!this.isConnected || this.ownerDocument !== document ||
        this.getRootNode().activeElement !== this || this.matches(':disabled')) return false;
    if (action === 'key') return true;
    if (action === 'copy') {
        if (this.type === 'password') return '';
        const selection = this.selectionStart != null
            ? this.value.substring(this.selectionStart, this.selectionEnd)
            : getSelection().toString();
        return selection.slice(0, 512 * 1024);
    }
    if (this.readOnly || !(this.matches('input:not([type=file]),textarea') || this.isContentEditable)) return false;
    return document.execCommand('insertText', false, text);
}"#;

pub(crate) const SELECTION: &str = r#"(() => {
    const el = document.activeElement;
    if (el?.type === 'password') return '';
    const selected = el?.selectionStart != null
        ? el.value.substring(el.selectionStart, el.selectionEnd)
        : getSelection().toString();
    return selected.slice(0, 512 * 1024);
})()"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_only_web_destinations_and_a_blank_tab() {
        assert_eq!(
            destination("https://example.com").as_deref(),
            Some("https://example.com/")
        );
        assert!(destination("javascript:alert(1)").is_none());
        assert!(destination("file:///local/fixture.txt").is_none());
        assert!(destination("https://user:pw@example.com").is_none());
        assert!(destination("chrome://settings").is_none());
        assert!(destination("data:text/html,test").is_none());
    }

    #[test]
    fn accessibility_order_uses_children_and_excludes_duplicate_labels() {
        let tree = json!({"nodes":[
            {"nodeId":"root", "childIds":["title","ignored","self"]},
            {"nodeId":"ignored", "ignored":true, "childIds":["link"]},
            {"nodeId":"link", "role":{"value":"link"}, "backendDOMNodeId":8,
                "name":{"value":"点击"}, "childIds":["caption"]},
            {"nodeId":"title", "role":{"value":"heading"}, "name":{"value":"标题"}},
            {"nodeId":"caption", "role":{"value":"StaticText"}, "name":{"value":"点击"}},
            {"nodeId":"self","childIds":["self"]}
        ]});
        let items = TextPage::from_tree(&tree, 4).items;
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].text, "标题");
        assert_eq!(items[1].id, 4 << 32 | 8);
        assert_eq!(items[1].text, "点击");
    }

    #[test]
    fn accessibility_combobox_distinguishes_autocomplete_and_submitted_option_values() {
        let tree = json!({"nodes":[{"nodeId":"1","role":{"value":"combobox"},
            "backendDOMNodeId":8, "value":{"value":"上海"}}]});
        let mut page = TextPage::from_tree(&tree, 7);
        page.describe(
            0,
            &json!({"nodeName":"SELECT", "children":[
                {"nodeName":"OPTION","attributes":["value","bj"],"children":[{"nodeValue":"北京"}]},
                {"nodeName":"OPTION","attributes":["value","sh"],"children":[{"nodeValue":"上海"}]}
            ]}),
        );
        assert_eq!(page.items[0].value, "sh");
        let mut page = TextPage::from_tree(&tree, 7);
        page.describe(
            0,
            &json!({"nodeName":"INPUT","attributes":["list","cities"]}),
        );
        assert_eq!(page.items[0].kind, Kind::Input);
        assert_eq!(page.items[0].value, "上海");
    }

    #[test]
    fn readable_text_preserves_line_breaks_without_terminal_escape_codes() {
        let tree = json!({"nodes":[{"nodeId":"1","role":{"value":"StaticText"},
            "name":{"value":"first\n\t中文\u{1b}[7m"}}]});
        let page = TextPage::from_tree(&tree, 3);
        assert_eq!(page.items[0].text, "first\n    中文[7m");
    }

    #[test]
    fn large_documents_return_a_bounded_partial_view() {
        let mut nodes = vec![
            json!({"nodeId":"root", "childIds": (0..100).map(|n|n.to_string()).collect::<Vec<_>>()}),
        ];
        nodes.extend((0..100).map(|id| json!({
            "nodeId":id.to_string(), "name":{"value":"w".repeat(8192)}, "role":{"value":"StaticText"}
        })));
        let page = TextPage::from_tree(&json!({"nodes":nodes}), 5);
        assert!(page.truncated);
        assert_eq!(page.items.len(), MAX_TEXT / 8192);
    }

    #[test]
    fn unverified_and_secret_input_values_are_redacted() {
        for node in [
            Value::Null,
            json!({"nodeName":"INPUT","attributes":["type","PASSWORD"]}),
        ] {
            let mut item = Item {
                kind: Kind::Input,
                value: "secret".into(),
                text: String::new(),
                url: String::new(),
                disabled: false,
                id: 1,
            };
            describe(&mut item, &node);
            assert!(item.value.chars().all(|ch| ch == '*'));
            assert!(item.disabled || item.kind == Kind::Password);
        }
    }
}
