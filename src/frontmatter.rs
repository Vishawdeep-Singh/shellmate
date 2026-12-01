//! Splits a markdown file like SKILL.md or BOT.md into its `key: value` header and its body.

use std::collections::HashMap;

pub fn parse(text: &str) -> (HashMap<String, String>, String) {
    let parts: Vec<&str> = text.splitn(3, "---").collect();
    let [_, header, body] = parts[..] else {
        return (HashMap::new(), text.trim().to_string());
    };
    let frontmatter = header
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect();
    (frontmatter, body.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_header_and_body() {
        let (frontmatter, body) = parse("---\nname: onyx\nmodel: a/b:free\n---\nBe brief.\n");

        assert_eq!(frontmatter["name"], "onyx");
        assert_eq!(frontmatter["model"], "a/b:free");
        assert_eq!(body, "Be brief.");
    }

    #[test]
    fn text_without_a_header_is_all_body() {
        let (frontmatter, body) = parse("Just instructions.\n");

        assert!(frontmatter.is_empty());
        assert_eq!(body, "Just instructions.");
    }
}
