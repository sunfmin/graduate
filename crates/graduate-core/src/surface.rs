//! The product's surface, as the product's own commands and its trot-cli
//! ledger answer it: what `parity` and `coverage` hold the map to. The effect
//! crate runs those commands and lists the ledger; this module reads them.

use std::collections::BTreeSet;

use yaml_rust2::Yaml;

use crate::json;

/// The directory of the product's trot-cli ledger that holds its flows, one
/// directory each: each is the surface item `flow/<directory>`.
pub const FLOWS: &str = "qa/flows";
/// The health checks every agent-cli server answers outside its OpenAPI, on
/// purpose: each the name `endpoint/<path>` of a server's surface.
const PROBES: [&str; 2] = ["healthz", "readyz"];

/// The product's surface: the items that need a place (its endpoints,
/// screens and flows), and every name a `to:` may use (those items, its
/// data, and their parts as `<item>#<part>`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Surface {
    items: BTreeSet<String>,
    names: BTreeSet<String>,
}

impl Surface {
    /// The items that need a place.
    pub fn items(&self) -> &BTreeSet<String> {
        &self.items
    }

    /// Whether a `to:` may use `name`: an item, data, or a part of either.
    pub fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Adds an item that needs a place.
    fn item(&mut self, id: String) {
        self.names.insert(id.clone());
        self.items.insert(id);
    }

    /// Adds the server's OpenAPI document: each operation the endpoint
    /// `endpoint/<operationId>` (its leading `/` dropped), each schema the
    /// name `data/<schema>` and each of its fields (its own properties, and
    /// those of each `oneOf`, `anyOf` and `allOf`) `data/<schema>#<field>`;
    /// and the health checks `PROBES`, which the server, an agent-cli tool,
    /// answers outside its OpenAPI, each a name `endpoint/<probe>` but no
    /// item, since no product chose them.
    pub fn add_openapi(&mut self, text: &str) -> Result<(), String> {
        let top = json(text)?;
        let Some(paths) = top["paths"].as_hash() else {
            return Err(String::from("it has no mapping `paths`"));
        };
        for (path, methods) in paths {
            let path = path.as_str().unwrap_or("?");
            let Some(methods) = methods.as_hash() else {
                return Err(format!("its path {path} is not a mapping"));
            };
            for (method, operation) in methods {
                let Some(id) = operation["operationId"].as_str() else {
                    let method = method.as_str().unwrap_or("?");
                    return Err(format!("the operation {method} {path} has no operationId"));
                };
                self.item(format!("endpoint/{}", id.trim_start_matches('/')));
            }
        }
        if let Some(schemas) = top["components"]["schemas"].as_hash() {
            for (name, schema) in schemas {
                let Some(name) = name.as_str() else { continue };
                self.names.insert(format!("data/{name}"));
                for field in fields(schema) {
                    self.names.insert(format!("data/{name}#{field}"));
                }
            }
        }
        for probe in PROBES {
            self.names.insert(format!("endpoint/{probe}"));
        }
        Ok(())
    }

    /// Adds the app's inventory, `{"screens": [{"name", "identifiers"}]}`:
    /// each screen the item `screen/<name>`, each of its accessibility
    /// identifiers the name `screen/<name>#<identifier>`.
    pub fn add_app(&mut self, text: &str) -> Result<(), String> {
        let top = json(text)?;
        let Some(screens) = top["screens"].as_vec() else {
            return Err(String::from("it has no list `screens`"));
        };
        for (at, screen) in screens.iter().enumerate() {
            let Some(name) = screen["name"].as_str() else {
                let at = at.saturating_add(1);
                return Err(format!("its screen {at} has no string `name`"));
            };
            self.item(format!("screen/{name}"));
            for identifier in screen["identifiers"].as_vec().into_iter().flatten() {
                if let Some(identifier) = identifier.as_str() {
                    self.names.insert(format!("screen/{name}#{identifier}"));
                }
            }
        }
        Ok(())
    }

    /// Adds a flow of the product's trot-cli ledger: the item `flow/<name>`.
    pub fn add_flow(&mut self, name: &str) {
        self.item(format!("flow/{name}"));
    }
}

/// What `name` is, or is a part of: the `<item>` of `<item>#<part>`.
pub fn whole(name: &str) -> &str {
    name.split_once('#').map_or(name, |(whole, _)| whole)
}

/// The fields of a schema: its own properties, and those of each schema of
/// its `oneOf`, `anyOf` and `allOf`.
fn fields(schema: &Yaml) -> BTreeSet<&str> {
    let mut fields = BTreeSet::new();
    let mut schemas = vec![schema];
    for key in ["oneOf", "anyOf", "allOf"] {
        schemas.extend(schema[key].as_vec().into_iter().flatten());
    }
    for schema in schemas {
        if let Some(properties) = schema["properties"].as_hash() {
            fields.extend(properties.keys().filter_map(Yaml::as_str));
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_that_does_not_read_is_refused_naming_where() {
        let mut surface = Surface::default();
        assert!(surface.add_openapi("{}").unwrap_err().contains("paths"));
        let missing = r#"{"paths": {"/a": {"post": {}}}}"#;
        assert!(
            surface
                .add_openapi(missing)
                .unwrap_err()
                .contains("operationId")
        );
        assert!(
            surface
                .add_app(r#"{"screens": [{}]}"#)
                .unwrap_err()
                .contains("screen 1")
        );
        assert!(surface.add_app("{}").unwrap_err().contains("screens"));
    }
}
