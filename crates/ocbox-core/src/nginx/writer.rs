//! Prints a directive tree back to nginx.conf text.

use super::Directive;

pub struct NginxWriter;

const INDENT: &str = "    ";

impl NginxWriter {
    pub fn write(nodes: &[Directive]) -> String {
        let mut out = String::new();
        write_nodes(nodes, 0, &mut out);
        out
    }

    pub fn format_arg(arg: &str) -> String {
        if arg.is_empty() {
            return "\"\"".into();
        }
        let needs_quotes = arg.chars().any(|ch| {
            ch.is_whitespace() || matches!(ch, '"' | '\'' | ';' | '{' | '}' | '#' | '\\')
        });
        if !needs_quotes {
            return arg.to_string();
        }
        format!("\"{}\"", arg.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn write_nodes(nodes: &[Directive], depth: usize, out: &mut String) {
    let pad = INDENT.repeat(depth);
    for node in nodes {
        if node.blank_before() && !out.is_empty() {
            out.push('\n');
        }
        for comment in node.leading_comments() {
            out.push_str(&pad);
            if comment.is_empty() {
                out.push('#');
            } else {
                out.push_str("# ");
                out.push_str(comment);
            }
            out.push('\n');
        }
        if node.is_comment_only() {
            continue;
        }
        out.push_str(&pad);
        out.push_str(node.name().unwrap_or_default());
        for arg in node.args() {
            out.push(' ');
            out.push_str(&NginxWriter::format_arg(arg));
        }
        if node.is_block() {
            out.push_str(" {\n");
            write_nodes(node.children_or_empty(), depth + 1, out);
            out.push_str(&pad);
            out.push('}');
        } else {
            out.push(';');
        }
        if let Some(comment) = node.inline_comment() {
            out.push_str(" # ");
            out.push_str(comment);
        }
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(NginxWriter::format_arg("4096"), "4096");
        assert_eq!(NginxWriter::format_arg("a b"), "\"a b\"");
        assert_eq!(NginxWriter::format_arg(""), "\"\"");
        assert_eq!(NginxWriter::format_arg("a\"b"), "\"a\\\"b\"");
    }
}
