//! Small operations shared by `ServerVm` and `LocationVm`.

use super::Directive;

/// Removes the first directive with `name` and returns it.
pub(crate) fn take(nodes: &mut Vec<Directive>, name: &str) -> Option<Directive> {
    let index = nodes
        .iter()
        .position(|directive| directive.name() == Some(name))?;
    Some(nodes.remove(index))
}

/// Like [`take`], but for a `proxy_set_header` whose header matches.
pub(crate) fn take_header(nodes: &mut Vec<Directive>, header: &str) -> Option<Directive> {
    let index = nodes.iter().position(|directive| {
        directive.name() == Some("proxy_set_header")
            && directive
                .args()
                .first()
                .is_some_and(|arg| arg.eq_ignore_ascii_case(header))
    })?;
    Some(nodes.remove(index))
}

/// Arguments of the first child with `name`, as one line.
pub(crate) fn child_args(parent: &Directive, name: &str) -> String {
    parent
        .children_or_empty()
        .iter()
        .find(|child| child.name() == Some(name))
        .map(Directive::args_line)
        .unwrap_or_default()
}

/// Value of a `proxy_set_header` child, or `fallback`.
pub(crate) fn header_value(directive: &Directive, header: &str, fallback: &str) -> String {
    directive
        .children_or_empty()
        .iter()
        .find(|child| {
            child.name() == Some("proxy_set_header")
                && child.args().len() >= 2
                && child.args()[0].eq_ignore_ascii_case(header)
        })
        .map(|child| child.args()[1].clone())
        .unwrap_or_else(|| fallback.to_string())
}

/// Splits a form value into directive arguments.
pub(crate) fn split_args(value: &str) -> Vec<String> {
    value.split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_named_node() {
        let mut nodes = vec![
            Directive::leaf_args("listen", &["4096"]),
            Directive::leaf_args("server_name", &["localhost"]),
        ];
        let taken = take(&mut nodes, "listen").unwrap();
        assert_eq!(taken.args(), ["4096"]);
        assert_eq!(nodes.len(), 1);
        assert!(take(&mut nodes, "listen").is_none());
    }

    #[test]
    fn takes_headers_case_insensitively() {
        let mut nodes = vec![Directive::leaf(
            "proxy_set_header",
            vec!["host".into(), "$host".into()],
        )];
        let taken = take_header(&mut nodes, "Host").unwrap();
        assert_eq!(taken.first_arg(), "host");
        assert!(nodes.is_empty());
    }

    #[test]
    fn splits_multiple_spaces() {
        assert_eq!(split_args("  a   b  "), ["a", "b"]);
        assert!(split_args("   ").is_empty());
    }
}
