//! Version conditions for pack dependencies. No package-manager resolution is involved.

use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Identifier {
    Number(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Version {
    core: [u64; 3],
    pre: Vec<Identifier>,
}

fn identifiers(raw: &str) -> Option<impl Iterator<Item = &str>> {
    raw.split('.')
        .all(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
        .then(|| raw.split('.'))
}

impl Version {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let raw = match raw.split_once('+') {
            Some((version, build)) => {
                let _ = identifiers(build)?;
                version
            }
            None => raw,
        };
        let (core, pre) = raw
            .split_once('-')
            .map_or((raw, None), |(c, p)| (c, Some(p)));
        let mut fields = core.split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let field = fields.next()?;
            if !field.bytes().all(|c| c.is_ascii_digit())
                || (field.len() > 1 && field.starts_with('0'))
            {
                return None;
            }
            *number = field.parse().ok()?;
        }
        if fields.next().is_some() {
            return None;
        }
        let mut version = Self {
            core: numbers,
            pre: Vec::new(),
        };
        if let Some(pre) = pre {
            for id in identifiers(pre)? {
                version.pre.push(if id.bytes().all(|c| c.is_ascii_digit()) {
                    if id.len() > 1 && id.starts_with('0') {
                        return None;
                    }
                    Identifier::Number(id.to_owned())
                } else {
                    Identifier::Text(id.to_owned())
                });
            }
        }
        Some(version)
    }

    fn precedence(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| self.pre.is_empty().cmp(&other.pre.is_empty()))
            .then_with(|| {
                self.pre
                    .iter()
                    .zip(&other.pre)
                    .map(|(a, b)| match (a, b) {
                        (Identifier::Number(a), Identifier::Number(b)) => {
                            a.len().cmp(&b.len()).then_with(|| a.cmp(b))
                        }
                        _ => a.cmp(b),
                    })
                    .find(|order| !order.is_eq())
                    .unwrap_or_else(|| self.pre.len().cmp(&other.pre.len()))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Exact,
    Gt,
    Ge,
    Lt,
    Le,
    Caret,
    Tilde,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Requirement(Vec<(Op, Version)>);

impl Requirement {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let mut clauses = Vec::new();
        for token in raw.split_ascii_whitespace() {
            let (op, value) = [
                (">=", Op::Ge),
                ("<=", Op::Le),
                (">", Op::Gt),
                ("<", Op::Lt),
                ("=", Op::Exact),
                ("^", Op::Caret),
                ("~", Op::Tilde),
            ]
            .into_iter()
            .find_map(|(prefix, op)| token.strip_prefix(prefix).map(|value| (op, value)))
            .unwrap_or((Op::Exact, token));
            clauses.push((op, Version::parse(value)?));
        }
        (!clauses.is_empty()).then_some(Self(clauses))
    }

    pub(super) fn matches(&self, version: &Version) -> bool {
        (version.pre.is_empty()
            || self
                .0
                .iter()
                .any(|(_, bound)| !bound.pre.is_empty() && bound.core == version.core))
            && self.0.iter().all(|(op, bound)| {
                let order = version.precedence(bound);
                match op {
                    Op::Exact => order.is_eq(),
                    Op::Gt => order.is_gt(),
                    Op::Ge => order.is_ge(),
                    Op::Lt => order.is_lt(),
                    Op::Le => order.is_le(),
                    Op::Caret => {
                        let last = bound.core.iter().position(|n| *n != 0).unwrap_or(2);
                        order.is_ge() && version.core[..=last] == bound.core[..=last]
                    }
                    Op::Tilde => order.is_ge() && version.core[..2] == bound.core[..2],
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_handle_zero_major_exact_build_and_prerelease_boundaries() {
        let matches = |req, ver| {
            Requirement::parse(req)
                .unwrap()
                .matches(&Version::parse(ver).unwrap())
        };
        assert!(matches("^0.3.0", "0.3.5"));
        assert!(!matches("^0.3.0", "0.4.0"));
        assert!(!matches("^0.0.3", "0.0.4"));
        assert!(matches("~1.2.3", "1.2.8"));
        assert!(!matches("~1.2.3", "1.3.0"));
        assert!(matches("0.3.0", "0.3.0+build.01"));
        assert!(!matches("0.3.0", "0.3.1"));
        assert!(matches(">=1.2.3-rc.2 <1.3.0", "1.2.3-rc.10"));
        assert!(!matches(">=1.2.3-rc.2 <1.3.0", "1.2.4-rc.1"));
        assert!(!matches(">=1.2.0 <1.3.0", "1.3.0"));
        assert!(Version::parse("1.0.0-01").is_none());
        assert!(Version::parse("01.0.0").is_none());
        assert!(Requirement::parse("^1.2").is_none());
    }
}
