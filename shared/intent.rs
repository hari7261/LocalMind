pub(crate) fn whole_document_request(question: &str) -> bool {
    let text = question
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_lowercase();
    let subject = text.replace("please ", "").replace("can you ", "");
    let verbs = [
        "summarize",
        "summarise",
        "give me a summary of",
        "provide a summary of",
    ];
    let subjects = [
        "",
        "it",
        "this",
        "the document",
        "this document",
        "the book",
        "this book",
        "the whole book",
        "the entire book",
        "the entire document",
        "the pdf",
        "this pdf",
    ];
    verbs.iter().any(|verb| {
        subject
            .strip_prefix(verb)
            .is_some_and(|tail| subjects.contains(&tail.trim()))
    }) || [
        "summary",
        "summary of this book",
        "give me a summary",
        "tell me the summary",
    ]
    .contains(&subject.as_str())
}

pub(crate) fn requested_words(request: &str) -> usize {
    let words = request.to_ascii_lowercase();
    let tokens = words
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    for pair in tokens.windows(2) {
        let amount = pair[0].parse::<usize>().ok().or_else(|| {
            [
                "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
                "ten",
            ]
            .iter()
            .position(|s| *s == pair[0])
        });
        if let Some(n) = amount {
            match pair[1] {
                "page" | "pages" => return n.saturating_mul(250),
                "word" | "words" => return n,
                _ => {}
            }
        }
    }
    0
}

pub fn creative_request(request: &str) -> bool {
    let lower = request.to_lowercase();
    lower.split(|c: char| !c.is_alphabetic()).any(|w| {
        matches!(
            w,
            "write"
                | "rewrite"
                | "compose"
                | "brainstorm"
                | "imagine"
                | "story"
                | "poem"
                | "essay"
                | "letter"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_whole_book_and_scoped_requests_separately() {
        assert!(whole_document_request("Can you summarize the book?"));
        assert!(!whole_document_request("Summarize chapter three"));
        assert_eq!(requested_words("write four pages of notes"), 1000);
        assert_eq!(requested_words("a 90-word letter"), 90);
    }
}

/// Offline state-code reference from https://einvoice1.gst.gov.in/Others/MasterCodes.
pub(crate) fn gst_reference(question: &str) -> Option<String> {
    let text = question.to_lowercase();
    if !text.contains("gst") { return None; }
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    let padded = format!(" {words} ");
    let matches = include_str!("gst-state-codes.tsv").lines().filter_map(|line| line.split_once('\t'))
        .filter(|(_, name)| padded.contains(&format!(" {name} ")))
        .map(|(code,name)| format!("{name}: {code}")).collect::<Vec<_>>();
    if matches.is_empty() { return None; }
    Some(format!("GST e-Invoice Master Codes: {}. These are two-digit state codes. A full GSTIN identifies a registered taxpayer and cannot be determined from a state alone.", matches.join(", ")))
}

#[cfg(test)]
mod gst_tests {
    use super::*;
    #[test]
    fn preserves_two_digit_codes_and_question_scope() {
        assert!(gst_reference("What is the GSTIN of Uttarakhand?").unwrap().contains("uttarakhand: 05"));
        assert!(gst_reference("Tell a story about Uttarakhand").is_none());
        assert!(gst_reference("What is my GSTIN?").is_none());
    }
}
