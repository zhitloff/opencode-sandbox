//! Editable view of one `server` block.

use super::directives::{child_args, parse_extras, render_extras, split_args, take};
use super::{Directive, LocationVm, NginxParseException};

const RESERVED_EXTRAS: &[&str] = &["listen", "server_name", "location", "server"];

#[derive(Clone, Debug)]
pub struct ServerVm {
    origin: Option<Directive>,
    pub listen: String,
    pub server_name: String,
    pub extra_directives: String,
    pub locations: Vec<LocationVm>,
}

impl Default for ServerVm {
    fn default() -> Self {
        Self {
            origin: None,
            listen: "8080".into(),
            server_name: "localhost".into(),
            extra_directives: String::new(),
            locations: Vec::new(),
        }
    }
}

impl ServerVm {
    pub fn from_origin(origin: &Directive) -> Self {
        let mut server = Self {
            origin: Some(origin.clone()),
            listen: child_args(origin, "listen"),
            server_name: child_args(origin, "server_name"),
            extra_directives: render_extras(origin, is_managed),
            locations: Vec::new(),
        };
        for child in origin.children_or_empty() {
            if child.name() == Some("location") && child.is_block() {
                server.locations.push(LocationVm::from_origin(child));
            }
        }
        server
    }

    pub fn create(
        listen: impl Into<String>,
        server_name: impl Into<String>,
        location_path: impl Into<String>,
        proxy_pass: impl Into<String>,
    ) -> Self {
        Self {
            origin: None,
            listen: listen.into(),
            server_name: server_name.into(),
            extra_directives: String::new(),
            locations: vec![LocationVm::new_default(location_path, proxy_pass)],
        }
    }

    /// The original block, kept so comments and unknown children survive a save.
    pub fn origin(&self) -> Option<&Directive> {
        self.origin.as_ref()
    }

    pub fn set_origin(&mut self, origin: Option<Directive>) {
        self.origin = origin;
    }

    pub fn summary(&self) -> String {
        let port = if self.listen.trim().is_empty() {
            "?"
        } else {
            self.listen.trim()
        };
        let target = self
            .locations
            .iter()
            .map(|location| location.proxy_pass.trim())
            .find(|value| !value.is_empty())
            .unwrap_or("—");
        format!("{port}  →  {target}")
    }

    pub fn apply_to_directive(&self) -> Result<Directive, NginxParseException> {
        let mut origin = match self.origin.clone() {
            Some(directive) if directive.is_block() => directive,
            _ => Directive::block("server", Vec::new(), Vec::new()),
        };
        let mut old: Vec<Directive> = origin.children_or_empty().to_vec();

        let mut listen =
            take(&mut old, "listen").unwrap_or_else(|| Directive::leaf("listen", Vec::new()));
        listen.set_args(split_args(&self.listen));

        let mut name = take(&mut old, "server_name")
            .unwrap_or_else(|| Directive::leaf("server_name", Vec::new()));
        name.set_args(split_args(&self.server_name));

        let extras = parse_extras(
            &self.extra_directives,
            is_reserved,
            "редактируется отдельным полем и не может быть в доп. директивах",
        )?;
        let mut location_directives = Vec::new();
        for location in &self.locations {
            location_directives.push(location.apply_to_directive()?);
        }

        let mut children = vec![listen, name];
        children.extend(extras);
        children.extend(location_directives);
        *origin.children_mut() = children;
        Ok(origin)
    }

    pub(crate) fn collect_warnings(&self, warnings: &mut Vec<String>) {
        if self.listen.trim().is_empty() {
            warnings.push(format!(
                "У сервера (server_name: {}) не указан listen.",
                self.server_name
            ));
        }
        for location in &self.locations {
            location.collect_warnings(warnings);
        }
    }
}

fn is_reserved(directive: &Directive) -> bool {
    !directive.is_comment_only() && RESERVED_EXTRAS.contains(&directive.name().unwrap_or_default())
}

fn is_managed(directive: &Directive) -> bool {
    !directive.is_comment_only()
        && matches!(
            directive.name(),
            Some("listen") | Some("server_name") | Some("location")
        )
}
