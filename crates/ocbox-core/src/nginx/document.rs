//! nginx-proxy.conf document: parse, expose servers to the UI, and write back.
//! Unknown top-level blocks (for example `stream`) stay untouched; the app
//! edits only `http.server`.

use super::{Directive, NginxParseException, NginxParser, NginxWriter, ServerVm};

#[derive(Clone, Debug)]
pub struct NginxDocument {
    root: Vec<Directive>,
}

impl NginxDocument {
    pub fn parse(text: &str) -> Result<Self, NginxParseException> {
        let root = NginxParser::new(text).parse()?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &[Directive] {
        &self.root
    }

    pub fn render(&self) -> String {
        NginxWriter::write(&self.root)
    }

    pub fn servers(&self) -> Vec<ServerVm> {
        let Some(http) = self.http_block_ref() else {
            return Vec::new();
        };
        http.children_or_empty()
            .iter()
            .filter(|child| child.name() == Some("server") && child.is_block())
            .map(ServerVm::from_origin)
            .collect()
    }

    /// Writes the current form state back into the directive tree.
    pub fn apply(&mut self, servers: &[ServerVm]) -> Result<(), NginxParseException> {
        let mut server_directives = Vec::new();
        for server in servers {
            server_directives.push(server.apply_to_directive()?);
        }

        let http = self.http_block(true).expect("http block is created");
        let mut children: Vec<Directive> = http
            .children_or_empty()
            .iter()
            .filter(|child| !(child.name() == Some("server") && child.is_block()))
            .cloned()
            .collect();
        children.extend(server_directives);
        *http.children_mut() = children;
        Ok(())
    }

    pub fn validate(&self, servers: &[ServerVm]) -> Vec<String> {
        let mut warnings = Vec::new();
        if servers.is_empty() {
            warnings.push("В http нет ни одного блока server.".into());
        }
        for server in servers {
            server.collect_warnings(&mut warnings);
        }
        warnings
    }

    fn http_block_ref(&self) -> Option<&Directive> {
        self.root
            .iter()
            .find(|directive| directive.name() == Some("http") && directive.is_block())
    }

    fn http_block(&mut self, create: bool) -> Option<&mut Directive> {
        let index = self
            .root
            .iter()
            .position(|directive| directive.name() == Some("http") && directive.is_block());
        if let Some(index) = index {
            return self.root.get_mut(index);
        }
        if !create {
            return None;
        }
        let mut http = Directive::block("http", Vec::new(), Vec::new());
        http.set_blank_before(!self.root.is_empty());
        self.root.push(http);
        self.root.last_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nginx::LocationVm;

    const CONF: &str = include_str!("../../../../docker-opencode/nginx-proxy.conf");

    #[test]
    fn parses_real_proxy_config() {
        let document = NginxDocument::parse(CONF).unwrap();
        let servers = document.servers();

        assert_eq!(servers.len(), 4);
        assert_eq!(
            servers
                .iter()
                .map(|server| server.listen.as_str())
                .collect::<Vec<_>>(),
            ["4096", "1234", "8000", "8001"]
        );
        assert_eq!(servers[0].locations[0].proxy_pass, "http://opencode:4096");
        assert_eq!(
            servers[1].locations[0].proxy_pass,
            "http://host.docker.internal:1234"
        );

        let big_moe = &servers[3].locations[0];
        assert_eq!(big_moe.host_header, "127.0.0.1");
        assert!(big_moe.http_version_11);
        assert!(big_moe.buffering_off);
    }

    #[test]
    fn round_trip_keeps_formatting_comments_and_blank_lines() {
        let rendered = NginxDocument::parse(CONF).unwrap().render();
        assert_eq!(rendered, CONF);
    }

    #[test]
    fn editing_host_keeps_comment_on_proxy_set_header() {
        let mut document = NginxDocument::parse(CONF).unwrap();
        let mut servers = document.servers();
        servers[3].locations[0].host_header = "example.local".into();

        document.apply(&servers).unwrap();
        let updated = document.render();

        assert!(updated.contains("proxy_set_header Host example.local;"));
        assert!(
            updated.contains("Сервер (llama-server/mlx и т.п.)"),
            "комментарий у proxy_set_header должен сохраниться"
        );
        let reparsed = NginxDocument::parse(&updated).unwrap();
        assert_eq!(
            reparsed.servers()[3].locations[0].host_header,
            "example.local"
        );
    }

    #[test]
    fn extra_directives_round_trip() {
        let mut document = NginxDocument::parse(CONF).unwrap();
        let mut servers = document.servers();
        servers[2].extra_directives = "# ограничение загрузки\nclient_max_body_size 10m;\n".into();
        servers[2].locations[0].extra_directives = "proxy_set_header X-Test 1;\n".into();

        document.apply(&servers).unwrap();
        let updated = document.render();

        assert!(updated.contains("client_max_body_size 10m;"));
        assert!(updated.contains("proxy_set_header X-Test 1;"));

        let reparsed = NginxDocument::parse(&updated).unwrap();
        assert_eq!(reparsed.servers().len(), 4);
        assert!(
            reparsed.servers()[2].locations[0]
                .extra_directives
                .contains("proxy_set_header X-Test 1;")
        );
    }

    #[test]
    fn managed_directive_in_extras_is_rejected() {
        let mut document = NginxDocument::parse(CONF).unwrap();
        let mut servers = document.servers();
        servers[0].locations[0].extra_directives = "proxy_pass http://evil:1;\n".into();
        assert!(document.apply(&servers).is_err());
    }

    #[test]
    fn creates_server_in_empty_http_block() {
        let mut document = NginxDocument::parse("events {\n}\n\nhttp {\n}\n").unwrap();
        let created =
            ServerVm::create("9000", "localhost", "/", "http://host.docker.internal:9000");
        document.apply(&[created]).unwrap();
        let rendered = document.render();

        assert!(rendered.contains("listen 9000;"));
        assert!(rendered.contains("proxy_pass http://host.docker.internal:9000;"));

        let reparsed = NginxDocument::parse(&rendered).unwrap();
        assert_eq!(reparsed.servers().len(), 1);
        assert_eq!(reparsed.servers()[0].listen, "9000");
    }

    #[test]
    fn reports_broken_braces() {
        let error = NginxDocument::parse("http {\n  server {\n}\n").unwrap_err();
        assert!(error.line() > 0);
        assert!(error.to_string().contains("Строка"));
    }

    #[test]
    fn empty_document_still_renders_http_block() {
        let mut document = NginxDocument::parse("").unwrap();
        document.apply(&[]).unwrap();
        assert!(document.render().contains("http {"));
    }

    #[test]
    fn extras_cannot_contain_locations() {
        let mut document = NginxDocument::parse(CONF).unwrap();
        let mut servers = document.servers();
        servers[0].extra_directives = "location /x { proxy_pass http://x; }\n".into();
        assert!(document.apply(&servers).is_err());
    }

    #[test]
    fn unknown_top_level_blocks_survive() {
        let text = "events {\n}\n\nstream {\n    server {\n        listen 1234;\n    }\n}\n";
        let mut document = NginxDocument::parse(text).unwrap();
        document.apply(&[]).unwrap();
        let rendered = document.render();
        assert!(rendered.contains("stream {"));
        assert!(!rendered.contains("proxy_pass"));
    }

    #[test]
    fn location_vm_summary() {
        let location = LocationVm::new_default("/", "http://x");
        assert_eq!(location.summary(), "/  →  http://x");
    }
}
