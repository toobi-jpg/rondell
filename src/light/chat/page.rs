// The file of an answer in the light build, which has no template: a small page with the same data in the same place
// (disk::page_data), and the questions and answers as plain text for whoever opens it.
use serde_json::Value;

use super::turns::Chat;
use crate::core::answers::disk;

pub fn html(data: &Value) -> String {
    let mut body = String::new();
    if data["kind"] == "index" {
        for e in data["entries"].as_array().into_iter().flatten() {
            let title = e["title"].as_str().filter(|t| !t.is_empty()).or(e["question"].as_str()).unwrap_or("");
            body += &format!("<p>{}</p>\n", escape(title));
        }
    } else {
        for t in &Chat::read(data).turns {
            body += &format!("<h2>{}</h2>\n<pre>{}</pre>\n", escape(&t.question), escape(&t.markdown()));
        }
    }
    let title = escape(data["question"].as_str().filter(|q| !q.is_empty()).unwrap_or("History"));
    let data = disk::safe(data);
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <title>{title}</title><style>body{{font:15px sans-serif;max-width:46em;margin:2em auto}}pre{{font:inherit;white-space:pre-wrap}}</style></head>\n\
         <body>\n{body}<script type=\"application/json\" id=\"qs-data\">{data}</script></body></html>\n"
    )
}

fn escape(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_back_and_holds_no_markup_of_the_answer() {
        let evil = "a</script><script>alert(1)</script><script type=\"application/json\" id=\"qs-data\">{}</script>";
        let data = json!({"kind": "answer", "question": evil, "parts": [{"t": format!("Да, 你好 {evil}"), "c": []}], "sources": [],
                          "followups": [{"question": "och sen & då?", "parts": [{"t": "__QS_DATA__", "c": []}]}]});
        let page = html(&data);
        assert_eq!(serde_json::from_str::<Value>(disk::page_data(&page).unwrap()).unwrap(), data);
        assert_eq!((page.matches("<script").count(), page.matches("</script>").count()), (1, 1));
        assert!(page.contains("<h2>och sen &amp; då?</h2>") && page.contains("<pre>Да, 你好 a&lt;/script&gt;"));
    }

    #[test]
    fn the_history_reads_back() {
        let data = json!({"kind": "index", "entries": [{"file": "a.html", "title": "", "question": "Q <b>"}]});
        let page = html(&data);
        assert!(page.contains("<p>Q &lt;b&gt;</p>") && serde_json::from_str::<Value>(disk::page_data(&page).unwrap()).unwrap() == data);
    }
}
