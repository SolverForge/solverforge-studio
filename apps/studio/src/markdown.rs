//! Parse top-level blocks separately so a wide table never widens the transcript.
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use serde_json::{Value, json};

pub(crate) fn blocks(source: &str) -> Value {
    let mut result = Vec::new();
    let mut events = Vec::new();
    let mut depth = 0usize;
    let mut link = false;
    let mut kind = "prose";
    let mut code = String::new();
    for event in Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    ) {
        // Never hand Qt author-supplied HTML, image URLs or local links.
        let event = match event {
            Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => continue,
            Event::Start(Tag::Link { ref dest_url, .. }) => {
                link = dest_url.starts_with("https://") || dest_url.starts_with("http://");
                if !link {
                    continue;
                }
                event
            }
            Event::End(TagEnd::Link) if !link => continue,
            other => other,
        };
        match &event {
            Event::Start(tag) => {
                if depth == 0 {
                    kind = match tag {
                        Tag::CodeBlock(_) => "code",
                        Tag::Table(_) => "table",
                        Tag::BlockQuote(_) => "quote",
                        Tag::Heading { .. } => "heading",
                        _ => "prose",
                    };
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            Event::Text(s) if kind == "code" => code.push_str(s),
            _ => {}
        }
        events.push(event);
        if depth == 0 {
            let mut text = String::new();
            if kind == "code" {
                text.push_str(code.strip_suffix('\n').unwrap_or(&code));
                code.clear();
                events.clear();
            } else {
                html::push_html(&mut text, events.drain(..));
                if kind == "table" {
                    text = text.replace("<table>", r#"<table width="100%" cellspacing="0" cellpadding="7" border="1" style="border-collapse:collapse">"#);
                }
            }
            result.push(json!({"kind":kind,"text":text}));
            kind = "prose";
        }
    }
    Value::Array(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_fence_and_finished_table_have_stable_blocks() {
        let source =
            "### Results\n\n**Cost** `x`\n\n|Plan|Cost|\n|---|---:|\n|A|6|\n\n```rs\na < b";
        let parts = blocks(source);
        assert_eq!(parts, blocks(&format!("{source}\n```")));
        assert_eq!(parts[0]["kind"], "heading");
        assert!(
            parts[1]["text"]
                .as_str()
                .unwrap()
                .contains("<strong>Cost</strong>")
        );
        assert_eq!(parts[2]["kind"], "table");
        assert_eq!(parts[3], json!({"kind":"code","text":"a < b"}));
    }
    #[test]
    fn only_explicit_web_links_leave_the_message() {
        let rendered = blocks(
            "<img src=x> ![label](http://server) [bad](file:///a) [good](https://example.org)",
        )
        .to_string();
        assert!(
            !rendered.contains("<img")
                && !rendered.contains("server")
                && !rendered.contains("file:")
        );
        assert!(rendered.contains("label") && rendered.contains("https://example.org"));
    }
}
