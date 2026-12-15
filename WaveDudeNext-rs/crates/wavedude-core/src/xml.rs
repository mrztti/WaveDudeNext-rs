//! A tiny XML tree reader/writer, enough for the sparse project and scheme files
//! (elements, attributes, comments, a skipped DOCTYPE, no mixed content).

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn new(name: &str) -> Self {
        Node { name: name.to_string(), ..Default::default() }
    }
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.attrs.push((key.to_string(), value.into()));
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            '\r' => o.push_str("&#13;"),
            '\t' => o.push_str("&#9;"),
            _ => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut o = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(j) = rest.find(';') {
            let ent = &rest[1..j];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                e if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
                e if e.starts_with('#') => e[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            match rep {
                Some(c) => {
                    o.push(c);
                    rest = &rest[j + 1..];
                }
                None => {
                    o.push('&');
                    rest = &rest[1..];
                }
            }
        } else {
            break;
        }
    }
    o.push_str(rest);
    o
}

pub fn parse(src: &str) -> Result<Node, String> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    let n = b.len();
    while i < n {
        if b[i] == '<' {
            if b[i..].starts_with(&['<', '!', '-', '-']) {
                let end = find(&b, i + 4, "-->").ok_or("unterminated comment")?;
                i = end + 3;
            } else if b[i..].starts_with(&['<', '?']) {
                let end = find(&b, i + 2, "?>").ok_or("unterminated declaration")?;
                i = end + 2;
            } else if b[i..].starts_with(&['<', '!']) {
                // DOCTYPE with optional internal subset in brackets
                let mut depth = 0;
                while i < n {
                    match b[i] {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        '>' if depth <= 0 => break,
                        _ => {}
                    }
                    i += 1;
                }
                i += 1;
            } else if i + 1 < n && b[i + 1] == '/' {
                let end = find(&b, i, ">").ok_or("unterminated end tag")?;
                let name: String = b[i + 2..end].iter().collect::<String>().trim().to_string();
                let node = stack.pop().ok_or("unbalanced end tag")?;
                if node.name != name {
                    return Err(format!("mismatched </{}> for <{}>", name, node.name));
                }
                match stack.last_mut() {
                    Some(p) => p.children.push(node),
                    None => root = Some(node),
                }
                i = end + 1;
            } else {
                // start tag
                i += 1;
                let ns = i;
                while i < n && !b[i].is_whitespace() && b[i] != '>' && b[i] != '/' {
                    i += 1;
                }
                let mut node = Node::new(&b[ns..i].iter().collect::<String>());
                loop {
                    while i < n && b[i].is_whitespace() {
                        i += 1;
                    }
                    if i >= n {
                        return Err("unterminated tag".into());
                    }
                    if b[i] == '/' {
                        // self-closing
                        i += 1;
                        if i < n && b[i] == '>' {
                            i += 1;
                        }
                        match stack.last_mut() {
                            Some(p) => p.children.push(node),
                            None => root = Some(node),
                        }
                        break;
                    }
                    if b[i] == '>' {
                        i += 1;
                        stack.push(node);
                        break;
                    }
                    let ks = i;
                    while i < n && b[i] != '=' && !b[i].is_whitespace() {
                        i += 1;
                    }
                    let key: String = b[ks..i].iter().collect();
                    while i < n && (b[i].is_whitespace() || b[i] == '=') {
                        i += 1;
                    }
                    let q = b[i];
                    if q != '"' && q != '\'' {
                        return Err(format!("bad attribute {}", key));
                    }
                    i += 1;
                    let vs = i;
                    while i < n && b[i] != q {
                        i += 1;
                    }
                    let val: String = b[vs..i].iter().collect();
                    i += 1;
                    node.attrs.push((key, unescape(&val)));
                }
            }
        } else {
            let s = i;
            while i < n && b[i] != '<' {
                i += 1;
            }
            let t: String = b[s..i].iter().collect();
            if let Some(p) = stack.last_mut() {
                if !t.trim().is_empty() {
                    p.text.push_str(&unescape(&t));
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err("unclosed element".into());
    }
    root.ok_or_else(|| "no root element".to_string())
}

fn find(b: &[char], from: usize, pat: &str) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    (from..b.len().saturating_sub(p.len() - 1)).find(|&i| b[i..i + p.len()] == p[..])
}

pub fn write(node: &Node) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    write_node(node, 0, &mut s);
    s
}

fn write_node(n: &Node, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    out.push_str(&pad);
    out.push('<');
    out.push_str(&n.name);
    for (k, v) in &n.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&escape(v));
        out.push('"');
    }
    if n.children.is_empty() && n.text.is_empty() {
        out.push_str(" />\n");
    } else if n.children.is_empty() {
        out.push('>');
        out.push_str(&escape(&n.text));
        out.push_str("</");
        out.push_str(&n.name);
        out.push_str(">\n");
    } else {
        out.push_str(">\n");
        for c in &n.children {
            write_node(c, depth + 1, out);
        }
        out.push_str(&pad);
        out.push_str("</");
        out.push_str(&n.name);
        out.push_str(">\n");
    }
}
