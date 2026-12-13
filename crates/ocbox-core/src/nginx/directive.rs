//! One nginx node: a directive (`listen 4096;`), a block (`server { … }`),
//! or a node that carries only comments.
//!
//! Comments above a node stay attached to it, so editing through the form does
//! not lose them. A node with `name == None` holds dangling comments only.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Directive {
    name: Option<String>,
    args: Vec<String>,
    children: Option<Vec<Directive>>,
    leading_comments: Vec<String>,
    inline_comment: Option<String>,
    blank_before: bool,
}

impl Directive {
    pub fn leaf(name: impl Into<String>, args: impl Into<Vec<String>>) -> Self {
        Self {
            name: Some(name.into()),
            args: args.into(),
            children: None,
            ..Self::default()
        }
    }

    pub fn leaf_args(name: impl Into<String>, args: &[&str]) -> Self {
        Self::leaf(
            name,
            args.iter()
                .map(|arg| (*arg).to_string())
                .collect::<Vec<_>>(),
        )
    }

    pub fn block(name: impl Into<String>, args: Vec<String>, children: Vec<Directive>) -> Self {
        Self {
            name: Some(name.into()),
            args,
            children: Some(children),
            ..Self::default()
        }
    }

    /// A node that contains only comments.
    pub fn comments(lines: Vec<String>) -> Self {
        Self {
            leading_comments: lines,
            ..Self::default()
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }

    pub fn children(&self) -> Option<&[Directive]> {
        self.children.as_deref()
    }

    pub fn children_or_empty(&self) -> &[Directive] {
        self.children.as_deref().unwrap_or(&[])
    }

    pub fn children_mut(&mut self) -> &mut Vec<Directive> {
        self.children.get_or_insert_with(Vec::new)
    }

    pub fn leading_comments(&self) -> &[String] {
        &self.leading_comments
    }

    pub fn leading_comments_mut(&mut self) -> &mut Vec<String> {
        &mut self.leading_comments
    }

    pub fn inline_comment(&self) -> Option<&str> {
        self.inline_comment.as_deref()
    }

    pub fn set_inline_comment(&mut self, comment: impl Into<String>) {
        self.inline_comment = Some(comment.into());
    }

    pub fn blank_before(&self) -> bool {
        self.blank_before
    }

    pub fn set_blank_before(&mut self, blank: bool) {
        self.blank_before = blank;
    }

    pub fn is_block(&self) -> bool {
        self.children.is_some()
    }

    pub fn is_comment_only(&self) -> bool {
        self.name.is_none()
    }

    pub fn first_arg(&self) -> &str {
        self.args.first().map(String::as_str).unwrap_or("")
    }

    pub fn set_args(&mut self, new_args: Vec<String>) {
        self.args = new_args;
    }

    pub fn set_args_str(&mut self, args: &[&str]) {
        self.args = args.iter().map(|arg| (*arg).to_string()).collect();
    }

    /// Arguments as one line, the way the form shows them.
    pub fn args_line(&self) -> String {
        self.args.join(" ")
    }
}

impl std::fmt::Display for Directive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_comment_only() {
            return match self.leading_comments.first() {
                Some(comment) => write!(f, "# {comment}"),
                None => f.write_str("(комментарий)"),
            };
        }
        let name = self.name.as_deref().unwrap_or_default();
        if self.args.is_empty() {
            write!(f, "{name};")
        } else {
            write!(f, "{name} {};", self.args_line())
        }
    }
}
