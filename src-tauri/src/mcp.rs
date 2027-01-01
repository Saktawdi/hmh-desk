use crate::access::{digest, limited};
use hmh_core::{Code, Engine, Result, doctor};
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item, value};
use zeroize::Zeroizing;

fn toggle_json(doc: &mut Value, host: &str, name: &str, enabled: bool) -> Result<()> {
    if host == "claude" {
        let disabled = doc
            .as_object_mut()
            .ok_or(Code::ErrMcpInvalid)?
            .entry("disabledMcpServers")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or(Code::ErrMcpInvalid)?;
        disabled.retain(|s| s != name);
        if !enabled {
            disabled.push(json!(name))
        }
    } else {
        let entry = doc["mcpServers"][name]
            .as_object_mut()
            .ok_or(Code::ErrMcpInvalid)?;
        entry.insert("disabled".into(), json!(!enabled));
    }
    Ok(())
}
fn transform(
    text: &str,
    toml: bool,
    host: &str,
    edit: Option<(&str, bool)>,
) -> Result<(Value, Zeroizing<String>)> {
    let mut items = vec![];
    let output = if toml {
        let mut doc = text
            .parse::<DocumentMut>()
            .map_err(|_| Code::ErrMcpInvalid)?;
        if let Some(table) = doc.get("mcp_servers").and_then(Item::as_table_like) {
            for (id, server) in table.iter() {
                if !server.is_table_like() {
                    return Err(Code::ErrMcpInvalid.into());
                }
                items.push(json!({"name":id,"enabled":server.get("enabled").and_then(Item::as_bool).unwrap_or(true)}));
            }
        }
        if let Some((name, state)) = edit {
            let entry = doc
                .get_mut("mcp_servers")
                .and_then(|i| i.get_mut(name))
                .and_then(Item::as_table_like_mut)
                .ok_or(Code::ErrArguments)?;
            entry.insert("enabled", value(state));
        }
        doc.to_string()
    } else {
        let mut doc: Value = serde_json::from_str(text)?;
        if let Some(servers) = doc["mcpServers"].as_object() {
            for (id, server) in servers {
                if !server.is_object() {
                    return Err(Code::ErrMcpInvalid.into());
                }
                let disabled = if host == "claude" {
                    doc["disabledMcpServers"]
                        .as_array()
                        .is_some_and(|l| l.iter().any(|s| s == id))
                } else {
                    server["disabled"].as_bool().unwrap_or(false)
                };
                items.push(json!({"name":id,"enabled":!disabled}));
            }
        }
        if let Some((name, state)) = edit {
            if !doc["mcpServers"][name].is_object() {
                return Err(Code::ErrArguments.into());
            }
            toggle_json(&mut doc, host, name, state)?;
        }
        serde_json::to_string_pretty(&doc)?
    };
    Ok((json!(items), Zeroizing::new(output)))
}
pub fn manage(
    e: &Engine,
    id: &str,
    edit: Option<(&str, bool, &str)>,
    replace: bool,
) -> Result<Value> {
    let path = e
        .hosts()?
        .remove(id)
        .and_then(|h| h.mcp)
        .ok_or(Code::ErrHostUnknown)?;
    let raw = limited(&path, 4 << 20)?;
    let text = std::str::from_utf8(&raw).map_err(|_| Code::ErrMcpInvalid)?;
    doctor::validate_mcp(&path, text)?;
    let hash = digest(raw.as_slice());
    let (servers, next) = transform(
        text,
        path.extension().is_some_and(|x| x == "toml"),
        id,
        edit.map(|(a, b, _)| (a, b)),
    )?;
    if let Some((_, _, prior)) = edit {
        if !replace || prior != hash {
            return Err(Code::ErrConflict.into());
        }
        doctor::validate_mcp(&path, &next)?;
        if digest(limited(&path, 4 << 20)?.as_slice()) != prior {
            return Err(Code::ErrConflict.into());
        }
        let file = e.write_mcp(id, &next, true)?;
        return Ok(json!({"backup":file}));
    }
    Ok(json!({"servers":servers,"revision":hash}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggle_never_returns_config() {
        let input = "[mcp_servers.demo]\ncommand='tool'\n# keep\n";
        let (items, out) = transform(input, true, "codex", Some(("demo", false))).unwrap();
        assert!(!items.to_string().contains("tool"));
        assert!(out.contains("enabled = false") && out.contains("# keep"));
        let json = r#"{"mcpServers":{"one":{"command":"tool"}},"keep":1}"#;
        let (_, out) = transform(json, false, "claude", Some(("one", false))).unwrap();
        let (items, _) = transform(&out, false, "claude", None).unwrap();
        assert_eq!(items[0]["enabled"], false);
        assert!(transform(json, false, "custom", Some(("other", false))).is_err())
    }
}
