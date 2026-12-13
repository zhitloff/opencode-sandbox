//! Editable view of one `location` block. Properties change freely; the nginx
//! tree is updated only in [`LocationVm::apply_to_directive`].

use super::directives::{child_args, header_value, split_args, take, take_header};
use super::{Directive, NginxParseException, NginxParser, NginxWriter};

const MANAGED_HEADERS: &[&str] = &["Host", "X-Real-IP", "X-Forwarded-For"];

#[derive(Clone, Debug)]
pub struct LocationVm {
    origin: Option<Directive>,
    pub path: String,
    pub proxy_pass: String,
    pub host_header: String,
    pub http_version_11: bool,
    pub buffering_off: bool,
    pub extra_directives: String,
}

impl Default for LocationVm {
    fn default() -> Self {
        Self {
            origin: None,
            path: "/".into(),
            proxy_pass: String::new(),
            host_header: "$host".into(),
            http_version_11: false,
            buffering_off: false,
            extra_directives: String::new(),
        }
    }
}

impl LocationVm {
    pub fn from_origin(origin: &Directive) -> Self {
        Self {
            origin: Some(origin.clone()),
            path: origin.args_line(),
            proxy_pass: child_args(origin, "proxy_pass"),
            host_header: header_value(origin, "Host", "$host"),
            http_version_11: child_args(origin, "proxy_http_version") == "1.1",
            buffering_off: child_args(origin, "proxy_buffering") == "off",
            extra_directives: render_extras(origin),
        }
    }

    pub fn new_default(path: impl Into<String>, proxy_pass: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            proxy_pass: proxy_pass.into(),
            ..Self::default()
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
        let target = if self.proxy_pass.trim().is_empty() {
            "—"
        } else {
            self.proxy_pass.trim()
        };
        if self.path.trim().is_empty() {
            target.to_string()
        } else {
            format!("{}  →  {target}", self.path.trim())
        }
    }

    pub fn apply_to_directive(&self) -> Result<Directive, NginxParseException> {
        let mut origin = match self.origin.clone() {
            Some(directive) if directive.is_block() => directive,
            _ => Directive::block("location", Vec::new(), Vec::new()),
        };

        let mut old: Vec<Directive> = origin.children_or_empty().to_vec();
        let mut pass = take(&mut old, "proxy_pass")
            .unwrap_or_else(|| Directive::leaf("proxy_pass", Vec::new()));
        pass.set_args(split_args(&self.proxy_pass));

        let mut host = take_header(&mut old, "Host")
            .unwrap_or_else(|| Directive::leaf("proxy_set_header", Vec::new()));
        let host_value = if self.host_header.trim().is_empty() {
            "$host"
        } else {
            self.host_header.trim()
        };
        host.set_args_str(&["Host", host_value]);

        let mut real_ip = take_header(&mut old, "X-Real-IP")
            .unwrap_or_else(|| Directive::leaf("proxy_set_header", Vec::new()));
        real_ip.set_args_str(&["X-Real-IP", "$remote_addr"]);

        let mut forwarded_for = take_header(&mut old, "X-Forwarded-For")
            .unwrap_or_else(|| Directive::leaf("proxy_set_header", Vec::new()));
        forwarded_for.set_args_str(&["X-Forwarded-For", "$proxy_add_x_forwarded_for"]);

        let http_version = take(&mut old, "proxy_http_version");
        let buffering = take(&mut old, "proxy_buffering");

        let mut children = vec![pass, host, real_ip, forwarded_for];
        if self.http_version_11 {
            let mut directive =
                http_version.unwrap_or_else(|| Directive::leaf("proxy_http_version", Vec::new()));
            directive.set_args_str(&["1.1"]);
            children.push(directive);
        }
        if self.buffering_off {
            let mut directive =
                buffering.unwrap_or_else(|| Directive::leaf("proxy_buffering", Vec::new()));
            directive.set_args_str(&["off"]);
            children.push(directive);
        }
        children.extend(parse_extras(&self.extra_directives)?);

        origin.set_args(split_args(&self.path));
        *origin.children_mut() = children;
        Ok(origin)
    }

    pub(crate) fn collect_warnings(&self, warnings: &mut Vec<String>) {
        if self.path.trim().is_empty() {
            warnings.push("У location не заполнен путь.".into());
        }
        if self.proxy_pass.trim().is_empty() {
            warnings.push(format!(
                "У location '{}' не заполнен proxy_pass.",
                self.path
            ));
        }
    }
}

fn parse_extras(text: &str) -> Result<Vec<Directive>, NginxParseException> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let parsed = NginxParser::parse_fragment(text)?;
    let mut result = Vec::new();
    for directive in parsed {
        if is_managed(&directive) {
            return Err(NginxParseException::new(
                format!(
                    "директива '{}' управляется формой и не может быть в доп. директивах",
                    directive.name().unwrap_or_default()
                ),
                0,
            ));
        }
        result.push(directive);
    }
    Ok(result)
}

fn is_managed(directive: &Directive) -> bool {
    if directive.is_comment_only() {
        return false;
    }
    match directive.name().unwrap_or_default() {
        "proxy_pass" | "proxy_http_version" | "proxy_buffering" => true,
        "proxy_set_header" => directive.args().first().is_some_and(|header| {
            MANAGED_HEADERS
                .iter()
                .any(|name| header.eq_ignore_ascii_case(name))
        }),
        _ => false,
    }
}

fn render_extras(origin: &Directive) -> String {
    let extras: Vec<Directive> = origin
        .children_or_empty()
        .iter()
        .filter(|directive| !is_managed(directive))
        .cloned()
        .collect();
    NginxWriter::write(&extras)
}
