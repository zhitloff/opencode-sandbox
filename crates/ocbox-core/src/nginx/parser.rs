//! Recursive nginx config parser. It understands directives with arguments,
//! blocks, quotes and comments, and keeps comments/blank lines so a config
//! edited through the app stays readable.

use super::Directive;

/// Syntax error with a line number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NginxParseException {
    message: String,
    line: usize,
}

impl NginxParseException {
    pub fn new(message: impl Into<String>, line: usize) -> Self {
        Self {
            message: message.into(),
            line,
        }
    }

    pub fn line(&self) -> usize {
        self.line
    }
}

impl std::fmt::Display for NginxParseException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line > 0 {
            write!(f, "Строка {}: {}", self.line, self.message)
        } else {
            f.write_str(&self.message)
        }
    }
}

impl std::error::Error for NginxParseException {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Comment,
    LBrace,
    RBrace,
    Semi,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Kind,
    text: String,
    line: usize,
}

/// nginx config parser.
pub struct NginxParser {
    tokens: Vec<Token>,
    pos: usize,
    last_line: usize,
}

impl NginxParser {
    pub fn new(text: &str) -> Self {
        Self {
            tokens: lex(text),
            pos: 0,
            last_line: 0,
        }
    }

    /// Parses a standalone fragment (directives without a wrapper).
    pub fn parse_fragment(text: &str) -> Result<Vec<Directive>, NginxParseException> {
        NginxParser::new(text).parse()
    }

    pub fn parse(&mut self) -> Result<Vec<Directive>, NginxParseException> {
        self.statements(false)
    }

    fn statements(&mut self, in_block: bool) -> Result<Vec<Directive>, NginxParseException> {
        let mut result = Vec::new();
        let mut pending_comments: Vec<String> = Vec::new();
        let mut pending_line: i64 = -1;
        let mut previous_end_line: i64 = 0;

        loop {
            let token = self.peek().clone();
            match token.kind {
                Kind::Eof => {
                    if in_block {
                        return Err(self.error("не закрыта фигурная скобка: ожидался '}'", &token));
                    }
                    Self::add_comment_node(
                        &mut result,
                        &mut pending_comments,
                        pending_line,
                        previous_end_line,
                    );
                    return Ok(result);
                }
                Kind::RBrace => {
                    if !in_block {
                        return Err(self.error("лишняя закрывающая скобка '}'", &token));
                    }
                    Self::add_comment_node(
                        &mut result,
                        &mut pending_comments,
                        pending_line,
                        previous_end_line,
                    );
                    self.advance();
                    return Ok(result);
                }
                Kind::Comment => {
                    if pending_comments.is_empty() {
                        pending_line = token.line as i64;
                    }
                    pending_comments.push(token.text);
                    self.advance();
                }
                Kind::Semi => return Err(self.error("лишний символ ';'", &token)),
                Kind::LBrace => return Err(self.error("неожиданная '{'", &token)),
                Kind::Word => {
                    let start_line = if pending_comments.is_empty() {
                        token.line as i64
                    } else {
                        pending_line
                    };
                    let mut directive = self.statement()?;
                    directive
                        .leading_comments_mut()
                        .extend(pending_comments.drain(..));
                    directive.set_blank_before(
                        previous_end_line > 0 && start_line - previous_end_line > 1,
                    );
                    previous_end_line = self.last_line as i64;
                    pending_line = -1;
                    result.push(directive);
                }
            }
        }
    }

    fn add_comment_node(
        target: &mut Vec<Directive>,
        comments: &mut Vec<String>,
        line: i64,
        previous_end_line: i64,
    ) {
        if comments.is_empty() {
            return;
        }
        let mut node = Directive::comments(std::mem::take(comments));
        node.set_blank_before(previous_end_line > 0 && line - previous_end_line > 1);
        target.push(node);
    }

    fn statement(&mut self) -> Result<Directive, NginxParseException> {
        let mut words: Vec<String> = Vec::new();
        while self.peek().kind == Kind::Word {
            words.push(self.peek().text.clone());
            self.advance();
        }
        let terminator = self.peek().clone();
        let first = words.first().cloned().unwrap_or_default();
        let rest: Vec<String> = if words.is_empty() {
            Vec::new()
        } else {
            words[1..].to_vec()
        };

        let directive = match terminator.kind {
            Kind::Semi => {
                self.advance();
                let mut directive = Directive::leaf(first, rest);
                if self.peek().kind == Kind::Comment && self.peek().line == terminator.line {
                    directive.set_inline_comment(self.peek().text.clone());
                    self.advance();
                }
                directive
            }
            Kind::LBrace => {
                self.advance();
                let children = self.statements(true)?;
                Directive::block(first, rest, children)
            }
            _ => {
                if words.is_empty() {
                    return Err(self.error("ожидалась директива", &terminator));
                }
                return Err(self.error(
                    format!("после '{}' ожидался ';' или '{{'", words[0]),
                    &terminator,
                ));
            }
        };
        if directive.name().is_some_and(str::is_empty) {
            return Err(self.error("ожидалось имя директивы", &terminator));
        }
        Ok(directive)
    }

    fn peek(&self) -> &Token {
        let index = self.pos.min(self.tokens.len().saturating_sub(1));
        &self.tokens[index]
    }

    fn advance(&mut self) {
        let last = self.tokens.len().saturating_sub(1);
        if self.pos < last {
            self.last_line = self.tokens[self.pos].line;
            self.pos += 1;
        } else {
            self.last_line = self.tokens[self.pos].line;
        }
    }

    fn error(&self, message: impl Into<String>, token: &Token) -> NginxParseException {
        NginxParseException::new(message, token.line)
    }
}

fn lex(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let length = chars.len();

    while index < length {
        let c = chars[index];
        if c == '\r' {
            index += 1;
            continue;
        }
        if c == '\n' {
            line += 1;
            index += 1;
            continue;
        }
        if c.is_whitespace() {
            index += 1;
            continue;
        }
        if c == '#' {
            let start = index + 1;
            while index < length && chars[index] != '\n' {
                index += 1;
            }
            let text: String = chars[start..index].iter().collect();
            tokens.push(Token {
                kind: Kind::Comment,
                text: text.trim().to_string(),
                line,
            });
            continue;
        }
        if c == '{' {
            tokens.push(Token {
                kind: Kind::LBrace,
                text: "{".into(),
                line,
            });
            index += 1;
            continue;
        }
        if c == '}' {
            tokens.push(Token {
                kind: Kind::RBrace,
                text: "}".into(),
                line,
            });
            index += 1;
            continue;
        }
        if c == ';' {
            tokens.push(Token {
                kind: Kind::Semi,
                text: ";".into(),
                line,
            });
            index += 1;
            continue;
        }

        let token_line = line;
        let mut word = String::new();
        while index < length {
            let ch = chars[index];
            if ch == '\n' || ch == '\r' {
                break;
            }
            if ch == '"' || ch == '\'' {
                let quote = ch;
                index += 1;
                while index < length && chars[index] != quote {
                    let current = chars[index];
                    if current == '\\' && index + 1 < length {
                        let next = chars[index + 1];
                        if next == quote || next == '\\' {
                            word.push(next);
                            index += 2;
                            continue;
                        }
                    }
                    if current == '\n' {
                        line += 1;
                    }
                    word.push(current);
                    index += 1;
                }
                if index < length {
                    index += 1;
                }
                continue;
            }
            if is_word_terminator(ch) {
                break;
            }
            word.push(ch);
            index += 1;
        }
        if word.is_empty() {
            // Protection against looping on an unexpected character.
            index += 1;
            continue;
        }
        tokens.push(Token {
            kind: Kind::Word,
            text: word,
            line: token_line,
        });
    }

    tokens.push(Token {
        kind: Kind::Eof,
        text: String::new(),
        line,
    });
    tokens
}

fn is_word_terminator(c: char) -> bool {
    c.is_whitespace() || matches!(c, ';' | '{' | '}')
}
